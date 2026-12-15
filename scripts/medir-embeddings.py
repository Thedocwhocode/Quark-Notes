#!/usr/bin/env python3
"""Path test for EmbeddingGemma 2 in llama-server (phase 20, deliverable 2a).

docs/PLANO-DE-MATURIDADE.md asks, before EmbeddingGemma 2 enters the app,
whether the llama-server sidecar the app already ships can run it in
embedding mode and give the vectors the model is meant to give. This script
answers on the runner, with no network once the files are on disk:

    python3 -I scripts/medir-embeddings.py <llama-server> <model.gguf> <reference.gguf> \
        [<mmproj.gguf> <mmproj-reference.gguf>]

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
memory the server held.

With the two projector files (the model's vision and audio encoders, 8-bit and
16-bit), it also runs the path test of deliverable 3a, the multimodal search.
The images and sounds are drawn and synthesized here from the ids in
crates/qn-semantic/tests/frases/midia.json, so nothing else is downloaded. It
checks, and fails the run when one is wrong:

- an image gives a vector of the same size as a text;
- an image embedded alone and inside a batch gives the same vector;
- the 8-bit projector and model give the same image vectors as the 16-bit ones;
- every question of the image battery (Portuguese and English) finds its image
  first among eight.

It reports, without judging, the image battery cut to 256 and 128 dimensions,
how far a question's best image scores below its best text note (which says
whether images and notes can share one ranked list), how fast images are read,
and the sound battery (three synthesized sounds), whose speech counterpart
comes with the recorded meetings of deliverable 5. Only the Python standard
library is used.
"""

from __future__ import annotations

import base64
import io
import itertools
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
import wave
import zlib
from pathlib import Path
from typing import Self

ROOT = Path(__file__).resolve().parent.parent
FRASES = ROOT / "crates/qn-semantic/tests/frases/frases.json"
NOTAS = ROOT / "crates/qn-ask/tests/avaliacao/notas.json"
MIDIA = ROOT / "crates/qn-semantic/tests/frases/midia.json"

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
    # `extra` holds more flags, such as the projector for images and sound.
    def __init__(self, exe: str, model: str, threads: int, extra: tuple[str, ...] = ()):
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
                *extra,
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

    # Embeds the inputs in one request; returns the unit vectors and the
    # number of tokens read. An input is a text or, with the projector, a
    # {"content": [...]} object holding an image or a sound.
    def embed(self, texts: list[str | dict]) -> tuple[list[list[float]], int]:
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


# The model's native size: every vector, text or medium, must have it.
NATIVE = 768


# Whether the server gave one vector per input and each has NATIVE
# coordinates; a short answer would let zip() skip inputs unchecked.
def well_formed(vectors: list[list[float]], inputs: int) -> bool:
    return len(vectors) == inputs and all(len(v) == NATIVE for v in vectors)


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


# --- Images and sounds for the multimodal battery (deliverable 3a) ---------

SIDE = 448
WHITE, BLACK, GRAY, LIGHT = (255, 255, 255), (0, 0, 0), (170, 170, 170), (225, 225, 225)
RED, BLUE = (210, 30, 40), (40, 80, 200)


class Canvas:
    """An RGB picture drawn pixel by pixel and saved as PNG."""

    # A picture of SIDE x SIDE filled with one color.
    def __init__(self, color: tuple[int, int, int] = WHITE):
        self.px = bytearray(bytes(color) * (SIDE * SIDE))

    # Paints one pixel, ignoring points outside the picture.
    def dot(self, x: int, y: int, color: tuple[int, int, int]) -> None:
        if 0 <= x < SIDE and 0 <= y < SIDE:
            i = (y * SIDE + x) * 3
            self.px[i : i + 3] = bytes(color)

    # Paints every pixel for which `inside(x, y)` holds.
    def shape(self, inside, color: tuple[int, int, int]) -> None:
        for y in range(SIDE):
            for x in range(SIDE):
                if inside(x, y):
                    self.dot(x, y, color)

    # Paints a filled rectangle from (x0, y0) to (x1, y1), ends excluded.
    def rect(self, x0: int, y0: int, x1: int, y1: int, color: tuple[int, int, int]) -> None:
        for y in range(max(y0, 0), min(y1, SIDE)):
            for x in range(max(x0, 0), min(x1, SIDE)):
                self.dot(x, y, color)

    # Paints a filled circle.
    def disc(self, cx: float, cy: float, r: float, color: tuple[int, int, int]) -> None:
        for y in range(int(cy - r), int(cy + r) + 1):
            for x in range(int(cx - r), int(cx + r) + 1):
                if (x - cx) ** 2 + (y - cy) ** 2 <= r * r:
                    self.dot(x, y, color)

    # Paints a line `width` pixels wide, as discs along it.
    def line(self, a: tuple[float, float], b: tuple[float, float], width: float, color) -> None:
        steps = int(max(abs(b[0] - a[0]), abs(b[1] - a[1]))) + 1
        for k in range(steps + 1):
            t = k / steps
            self.disc(a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, width / 2, color)

    # The picture as PNG bytes (8-bit RGB, no filter), with the standard library.
    def png(self) -> bytes:
        rows = b"".join(b"\x00" + bytes(self.px[y * SIDE * 3 : (y + 1) * SIDE * 3]) for y in range(SIDE))

        # One PNG chunk: length, kind, data and the CRC of kind and data.
        def chunk(kind: bytes, data: bytes) -> bytes:
            body = kind + data
            return len(data).to_bytes(4, "big") + body + zlib.crc32(body).to_bytes(4, "big")

        header = SIDE.to_bytes(4, "big") * 2 + bytes([8, 2, 0, 0, 0])
        return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b"")


# Axes with a light grid, as in the three charts.
def axes(c: Canvas) -> None:
    for k in range(1, 8):
        c.rect(60, 40 + k * 45, SIDE - 30, 41 + k * 45, LIGHT)
    c.line((60, 40), (60, SIDE - 50), 3, BLACK)
    c.line((60, SIDE - 50), (SIDE - 30, SIDE - 50), 3, BLACK)


# A line chart: two series (systolic and diastolic) over 14 days.
def draw_linha_pressao(c: Canvas) -> None:
    axes(c)
    high = [138, 142, 135, 150, 146, 139, 155, 149, 141, 158, 152, 144, 160, 151]
    low = [86, 90, 84, 95, 92, 88, 97, 93, 89, 99, 94, 90, 101, 95]
    for series, color in ((high, RED), (low, BLUE)):
        pts = [(80 + i * 24, SIDE - 50 - (v - 60) * 3) for i, v in enumerate(series)]
        for a, b in itertools.pairwise(pts):
            c.line(a, b, 4, color)
        for p in pts:
            c.disc(p[0], p[1], 5, color)


# A bar chart: six bars of different heights.
def draw_barras(c: Canvas) -> None:
    axes(c)
    for i, h in enumerate((120, 210, 160, 300, 90, 250)):
        x = 80 + i * 55
        c.rect(x, SIDE - 50 - h, x + 38, SIDE - 51, BLUE)


# A pie chart: four slices of different colors.
def draw_pizza(c: Canvas) -> None:
    cuts = [(0.0, (220, 60, 60)), (0.35, (60, 120, 220)), (0.6, (240, 190, 40)), (0.85, (60, 170, 90))]
    cx = cy = SIDE / 2

    # The slice color at (x, y), or None outside the circle.
    def color_at(x: int, y: int):
        if (x - cx) ** 2 + (y - cy) ** 2 > 170**2:
            return None
        turn = (math.atan2(y - cy, x - cx) / (2 * math.pi)) % 1.0
        return [col for start, col in cuts if turn >= start][-1]

    for y in range(SIDE):
        for x in range(SIDE):
            col = color_at(x, y)
            if col:
                c.dot(x, y, col)


# A scatter plot: dots around a rising line, from a fixed pseudo-random walk.
def draw_dispersao(c: Canvas) -> None:
    axes(c)
    seed = 7
    for i in range(70):
        seed = (seed * 1103515245 + 12345) % 2**31
        jitter = (seed % 90) - 45
        x = 80 + i * 4.6
        c.disc(x, SIDE - 100 - i * 4 + jitter, 5, BLACK)


# A sunset: sky from orange to purple, half a sun and a dark sea.
def draw_por_do_sol(c: Canvas) -> None:
    horizon = 280
    for y in range(horizon):
        t = y / horizon
        c.rect(0, y, SIDE, y + 1, (int(120 + 135 * t), int(40 + 100 * t), int(140 - 100 * t)))
    c.disc(SIDE / 2, horizon, 80, (255, 220, 60))
    c.rect(0, horizon, SIDE, SIDE, (20, 40, 90))
    for k in range(6):
        y = horizon + 20 + k * 25
        c.rect(int(SIDE / 2 - 70 + k * 8), y, int(SIDE / 2 + 70 - k * 8), y + 4, (230, 150, 60))


# A chessboard of 8 x 8 squares.
def draw_xadrez(c: Canvas) -> None:
    step = SIDE // 8
    for i in range(8):
        for j in range(8):
            if (i + j) % 2:
                c.rect(i * step, j * step, (i + 1) * step, (j + 1) * step, BLACK)


# A red heart on light pink, from the curve (x² + y² - 1)³ - x² y³ <= 0.
def draw_coracao(c: Canvas) -> None:
    c.rect(0, 0, SIDE, SIDE, (250, 225, 230))

    # Whether (x, y) falls inside the heart curve.
    def inside(x: int, y: int) -> bool:
        u, v = (x - SIDE / 2) / 140, -(y - SIDE / 2 - 10) / 140
        return (u * u + v * v - 1) ** 3 - u * u * v**3 <= 0

    c.shape(inside, (200, 20, 40))


# A table: a gray header row, alternating rows and cell borders.
def draw_tabela(c: Canvas) -> None:
    top, rows, cols, h = 40, 9, 4, 40
    left, right = 30, SIDE - 30
    for r in range(rows):
        color = (190, 190, 190) if r == 0 else ((240, 240, 240) if r % 2 else WHITE)
        c.rect(left, top + r * h, right, top + (r + 1) * h, color)
    for r in range(rows + 1):
        c.rect(left, top + r * h, right, top + r * h + 2, GRAY)
    for k in range(cols + 1):
        x = left + k * (right - left) // cols
        c.rect(x, top, x + 2, top + rows * h, GRAY)


# The image with this id from midia.json, as a data URI.
def image(id: str) -> str:
    c = Canvas()
    globals()[f"draw_{id}"](c)
    return "data:image/png;base64," + base64.b64encode(c.png()).decode()


RATE = 16000  # the model card asks for mono at 16 kHz


# Three seconds of the sound with this id from midia.json, as 16-bit WAV.
def sound(id: str) -> str:
    seed, phase, frames = 11, 0.0, bytearray()
    for n in range(3 * RATE):
        t = n / RATE
        if id == "bipe":
            value = 0.5 * math.sin(2 * math.pi * 1000 * t)
        elif id == "sirene":
            phase += 2 * math.pi * (900 + 300 * math.sin(2 * math.pi * 2 * t)) / RATE
            value = 0.5 * math.sin(phase)
        else:
            seed = (seed * 1103515245 + 12345) % 2**31
            value = 0.5 * (seed / 2**30 - 1.0)
        frames += int(value * 32767).to_bytes(2, "little", signed=True)
    buf = io.BytesIO()
    with wave.open(buf, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes(bytes(frames))
    return base64.b64encode(buf.getvalue()).decode()


# One embedding input holding only this image (no prefix: the model card
# says media go without one).
def image_input(uri: str) -> dict:
    return {"content": [{"type": "image_url", "image_url": {"url": uri}}]}


# One embedding input holding only this sound.
def sound_input(data: str) -> dict:
    return {"content": [{"type": "input_audio", "input_audio": {"data": data, "format": "wav"}}]}


# How many questions find their medium first with vectors cut to `dim`,
# with a line for each miss at full size.
def media_ranking(qs, ms, ids, questions, dim: int) -> tuple[int, float]:
    cut = [unit(m[:dim]) for m in ms]
    right, margins = 0, []
    for q, item in zip(qs, questions):
        scores = [cos(unit(q[:dim]), m) for m in cut]
        want = ids.index(item["midia"])
        best_wrong = max(s for i, s in enumerate(scores) if i != want)
        right += scores[want] > best_wrong
        margins.append(scores[want] - best_wrong)
        if scores[want] <= best_wrong and dim == len(q):
            print(f"  errou: {item['texto']} -> {ids[scores.index(max(scores))]}")
    return right, statistics.mean(margins)


# One shared list of images and notes (deliverable 3b), as the app would
# show a search: for each question, where its image lands among every image
# and note, and whether the note that talks about the same figure comes
# above it. Only reports; the plan picks one list or two from these lines.
def shared_list_line(qs, images, ids, questions, related, others) -> str:
    pool = images + related + others
    top3 = first = above = 0
    diffs = []
    for q, item in zip(qs, questions):
        want = ids.index(item["midia"])
        scores = [cos(q, v) for v in pool]
        rank = 1 + sum(s > scores[want] for s in scores)
        top3 += rank <= 3
        first += rank == 1
        note = scores[len(images) + want]
        above += note > scores[want]
        diffs.append(note - scores[want])
    n = len(qs)
    return (
        f"lista unica: imagem certa entre as 3 primeiras em {top3}/{n}, em primeiro em {first}/{n}; "
        f"nota da figura acima da imagem em {above}/{n}, nota menos imagem {statistics.mean(diffs):+.3f} "
        f"(de {min(diffs):+.3f} a {max(diffs):+.3f}) (só informa)"
    )


# The multimodal part: images and sounds through the projector. Returns
# whether a check that proves the path failed.
def media_checks(exe: str, model: str, reference: str, mmproj: str, mmproj_ref: str, threads: int) -> bool:
    midia = json.loads(MIDIA.read_text(encoding="utf-8"))
    frases = json.loads(FRASES.read_text(encoding="utf-8"))
    ids = [m["id"] for m in midia["imagens"]]
    images = [image_input(image(i)) for i in ids]
    questions = [QUERY.format(q["texto"]) for q in midia["perguntas"]]
    notes = [DOCUMENT.format(d["titulo"], d["texto"]) for d in frases["documentos"]]
    failed = False

    with Server(exe, model, threads, ("--mmproj", mmproj)) as srv:
        print(f"midia carga: {srv.load_seconds:.0f}")
        start = time.monotonic()
        alone = [srv.embed([m])[0][0] for m in images]
        rate = len(images) / (time.monotonic() - start)
        print(f"midia dimensao: {len(alone[0])}")
        batched, _ = srv.embed(images)
        failed |= not (well_formed(alone, len(images)) and well_formed(batched, len(images)))
        same = min(cos(a, b) for a, b in zip(alone, batched))
        print(f"midia lote: menor semelhança entre sozinha e em lote {same:.4f}")
        failed |= same < SAME_IN_BATCH
        qs = [srv.embed([q])[0][0] for q in questions]
        failed |= not well_formed(qs, len(questions))
        for dim in (NATIVE, 256, 128):
            right, margin = media_ranking(qs, alone, ids, midia["perguntas"], dim)
            print(f"imagens {dim}: {right}/{len(qs)}, folga média {margin:.3f}")
            failed |= dim == NATIVE and right != len(qs)
        ns, _ = srv.embed(notes)
        # Positive: the question's best image beats its best (unrelated) note.
        gaps = [max(cos(q, m) for m in alone) - max(cos(q, n) for n in ns) for q in qs]
        print(
            f"distancia entre modos: melhor imagem menos melhor nota {statistics.mean(gaps):+.3f} "
            f"(de {min(gaps):+.3f} a {max(gaps):+.3f})"
        )
        # The notes about each figure, in the order of the images.
        by_id = {n["midia"]: n for n in midia["notas_da_figura"]}
        related, _ = srv.embed([DOCUMENT.format(by_id[i]["titulo"], by_id[i]["texto"]) for i in ids])
        failed |= not well_formed(related, len(ids))
        print(shared_list_line(qs, alone, ids, midia["perguntas"], related, ns))
        print(f"midia velocidade: {rate:.2f} imagens/s, memoria {srv.peak_gib():.2f} GiB, threads {threads}")
        sound_ids = [s["id"] for s in midia["sons"]]
        sounds = [srv.embed([sound_input(sound(i))])[0][0] for i in sound_ids]
        sqs = [srv.embed([QUERY.format(q["texto"])])[0][0] for q in midia["perguntas_sons"]]
        right, margin = media_ranking(sqs, sounds, sound_ids, midia["perguntas_sons"], NATIVE)
        print(f"sons {NATIVE}: {right}/{len(sqs)}, folga média {margin:.3f} (só informa)")

    with Server(exe, reference, threads, ("--mmproj", mmproj_ref)) as ref:
        full = [ref.embed([m])[0][0] for m in images]
    failed |= not well_formed(full, len(images))
    near = min(cos(a, b) for a, b in zip(alone, full))
    print(f"midia referencia: menor semelhança com a precisão completa {near:.4f}")
    failed |= near < SAME_AS_REFERENCE
    return failed


# Runs every check and prints one line each; the exit code is 1 when a
# check that proves the path fails.
def main() -> int:
    if len(sys.argv) not in (4, 6):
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
        batched, _ = srv.embed(documents)
        failed |= not (well_formed(alone, len(texts)) and well_formed(batched, len(documents)))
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
    failed |= not well_formed(full, len(texts))
    near = min(cos(a, b) for a, b in zip(alone, full))
    print(f"referencia: menor semelhança com a precisão completa {near:.4f}")
    failed |= near < SAME_AS_REFERENCE

    if len(sys.argv) == 6:
        failed |= media_checks(exe, model, reference, sys.argv[4], sys.argv[5], threads)

    print("resultado: " + ("falhou" if failed else "ok"))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
