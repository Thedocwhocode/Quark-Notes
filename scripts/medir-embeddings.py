#!/usr/bin/env python3
"""Path test for EmbeddingGemma 2 in llama-server (phase 20, deliverable 2a).

docs/PLANO-DE-MATURIDADE.md asks, before EmbeddingGemma 2 enters the app,
whether the llama-server sidecar the app already ships can run it in
embedding mode and give the vectors the model is meant to give. This script
answers on the runner, with no network once the files are on disk:

    python3 -I scripts/medir-embeddings.py <llama-server> <model.gguf> <reference.gguf>

<model.gguf> is the file the app would download (Q8_0); <reference.gguf> is
the same model at full precision (BF16), the closest thing to the original
weights llama-server reads. It checks, and fails the run when one is wrong:

- the vectors have 768 dimensions, the model's native size;
- a text embedded alone and inside a batch gives the same vector, since the
  index embeds notes in batches and questions one at a time;
- the Q8_0 vectors match the BF16 ones;
- in the battery of crates/qn-semantic/tests/frases, every question (Portuguese,
  English, Spanish and Chinese) finds its note first among twelve.

It also reports, without judging, the same battery cut to 256 and 128
dimensions (the model's Matryoshka sizes), how long the model takes to load,
how fast it reads the 25 notes of the evaluation one at a time, and the most
memory the server held. Only the Python standard library is used.
"""

from __future__ import annotations

import json
import math
import os
import socket
import statistics
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
from pathlib import Path
from typing import Self

ROOT = Path(__file__).resolve().parent.parent
FRASES = ROOT / "crates/qn-semantic/tests/frases/frases.json"
NOTAS = ROOT / "crates/qn-ask/tests/avaliacao/notas.json"

# The model card's prefixes for search: the question as a query, the note as
# a titled document.
QUERY = "task: search result | query: {}"
DOCUMENT = "title: {} | text: {}"

# Below these the path is wrong, not just imprecise.
SAME_IN_BATCH = 0.999
SAME_AS_REFERENCE = 0.98


# A port nobody holds right now, for one server at a time.
def free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


class Server:
    """One llama-server in embedding mode, stopped when the block ends."""

    # Starts the server with the app's offline flags plus embedding mode,
    # and waits until /health answers 200 (it answers 503 while loading).
    def __init__(self, exe: str, model: str, threads: int):
        self.base = f"http://127.0.0.1:{free_port()}"
        # Closed in stop(), which every path out of this object reaches.
        self.log = tempfile.TemporaryFile()  # noqa: SIM115
        # A batch must hold a whole text: an embedding model reads it at once.
        self.proc = subprocess.Popen(
            [
                exe,
                "--model",
                model,
                "--host",
                "127.0.0.1",
                "--port",
                self.base.rsplit(":", 1)[1],
                "--embeddings",
                "--ctx-size",
                "2048",
                "--batch-size",
                "2048",
                "--ubatch-size",
                "2048",
                "--threads",
                str(threads),
                "--parallel",
                "1",
                "--no-webui",
                "--offline",
            ],
            stdout=self.log,
            stderr=subprocess.STDOUT,
            env={"PATH": os.environ.get("PATH", "")},
        )
        start = time.monotonic()
        while not self.healthy():
            if self.proc.poll() is not None or time.monotonic() - start > 600:
                # The log is read before stop() closes it.
                tail = self.tail()
                self.stop()
                sys.exit(f"o servidor não carregou {model}:\n{tail}")
            time.sleep(0.5)
        self.load_seconds = time.monotonic() - start

    # Whether /health answers 200 yet.
    def healthy(self) -> bool:
        try:
            with urllib.request.urlopen(self.base + "/health", timeout=2) as r:
                return r.status == 200
        except (urllib.error.URLError, OSError):
            return False

    # The last lines the server wrote, for a failure message.
    def tail(self) -> str:
        self.log.seek(0)
        return "\n".join(self.log.read().decode(errors="replace").splitlines()[-40:])

    # Embeds the texts in one request; returns the unit vectors and the
    # number of tokens read.
    def embed(self, texts: list[str]) -> tuple[list[list[float]], int]:
        req = urllib.request.Request(
            self.base + "/v1/embeddings",
            data=json.dumps({"input": texts}).encode(),
            headers={"Content-Type": "application/json"},
        )
        with urllib.request.urlopen(req, timeout=600) as r:
            body = json.load(r)
        rows = sorted(body["data"], key=lambda d: d["index"])
        return [unit(d["embedding"]) for d in rows], int(body["usage"]["prompt_tokens"])

    # The most memory the server held, in GiB, from the kernel.
    def peak_gib(self) -> float:
        for line in Path(f"/proc/{self.proc.pid}/status").read_text().splitlines():
            if line.startswith("VmHWM:"):
                return int(line.split()[1]) / 1048576
        return float("nan")

    # Stops the server and drops its log.
    def stop(self) -> None:
        if self.proc.poll() is None:
            self.proc.kill()
            self.proc.wait()
        self.log.close()

    # The server itself, for a "with" block.
    def __enter__(self) -> Self:
        return self

    # Stops the server when the "with" block ends, even on an error.
    def __exit__(self, *_: object) -> None:
        self.stop()


# The vector scaled to length 1 (the model card asks for it after a cut).
def unit(v: list[float]) -> list[float]:
    n = math.sqrt(sum(x * x for x in v)) or 1.0
    return [x / n for x in v]


# Cosine similarity of two unit vectors.
def cos(a: list[float], b: list[float]) -> float:
    return sum(x * y for x, y in zip(a, b))


# How many questions find their note first with vectors cut to `dim`, per
# language, and the mean margin of the right note over the best wrong one.
def ranking(qs: list[list[float]], ds: list[list[float]], frases: dict, dim: int) -> tuple[int, dict, float]:
    ids = [d["id"] for d in frases["documentos"]]
    cut_d = [unit(d[:dim]) for d in ds]
    right, by_lang, margins = 0, {}, []
    for q, item in zip(qs, frases["perguntas"]):
        scores = [cos(unit(q[:dim]), d) for d in cut_d]
        want = ids.index(item["documento"])
        best_wrong = max(s for i, s in enumerate(scores) if i != want)
        ok = scores[want] > best_wrong
        right += ok
        got, total = by_lang.get(item["lingua"], (0, 0))
        by_lang[item["lingua"]] = (got + ok, total + 1)
        margins.append(scores[want] - best_wrong)
        if not ok and dim == len(q):
            print(f"  errou: {item['texto']} -> {ids[scores.index(max(scores))]}")
    return right, by_lang, statistics.mean(margins)


# The battery's line for one size of vector.
def ranking_line(qs, ds, frases, dim: int) -> tuple[str, bool]:
    right, by_lang, margin = ranking(qs, ds, frases, dim)
    total = len(frases["perguntas"])
    langs = ", ".join(f"{k} {g}/{t}" for k, (g, t) in by_lang.items())
    return f"acertos {dim}: {right}/{total} ({langs}), folga média {margin:.3f}", right == total


# Runs every check and prints one line each; the exit code is 1 when a
# check that proves the path fails.
def main() -> int:
    if len(sys.argv) != 4:
        sys.exit(__doc__)
    exe, model, reference = sys.argv[1:4]
    threads = os.cpu_count() or 1
    frases = json.loads(FRASES.read_text(encoding="utf-8"))
    questions = [QUERY.format(q["texto"]) for q in frases["perguntas"]]
    documents = [DOCUMENT.format(d["titulo"], d["texto"]) for d in frases["documentos"]]
    texts = questions + documents
    failed = False

    with Server(exe, model, threads) as srv:
        print(f"carga: {srv.load_seconds:.0f}")
        alone = [srv.embed([t])[0][0] for t in texts]
        dim = len(alone[0])
        print(f"dimensao: {dim}")
        failed |= dim != 768
        batched, _ = srv.embed(documents)
        same = min(cos(a, b) for a, b in zip(alone[len(questions) :], batched))
        print(f"lote: menor semelhança entre sozinho e em lote {same:.4f}")
        failed |= same < SAME_IN_BATCH
        qs, ds = alone[: len(questions)], alone[len(questions) :]
        for d in (dim, 256, 128):
            line, ok = ranking_line(qs, ds, frases, d)
            print(line)
            failed |= d == dim and not ok
        notes = [
            DOCUMENT.format(n["title"], n["body"]) for n in json.loads(NOTAS.read_text(encoding="utf-8"))
        ]
        rates, tokens = [], 0
        for _ in range(3):
            start, tokens = time.monotonic(), 0
            for n in notes:
                tokens += srv.embed([n])[1]
            rates.append(len(notes) / (time.monotonic() - start))
        rate = statistics.median(rates)
        print(
            f"velocidade: {rate:.1f} textos/s ({rate * tokens / len(notes):.0f} tokens/s, "
            f"{tokens / len(notes):.0f} tokens por texto), memoria {srv.peak_gib():.2f} GiB, threads {threads}"
        )

    with Server(exe, reference, threads) as ref:
        full = [ref.embed([t])[0][0] for t in texts]
    near = min(cos(a, b) for a, b in zip(alone, full))
    print(f"referencia: menor semelhança com a precisão completa {near:.4f}")
    failed |= near < SAME_AS_REFERENCE

    print("resultado: " + ("falhou" if failed else "ok"))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
