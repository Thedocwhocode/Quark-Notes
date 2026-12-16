#!/usr/bin/env python3
"""Lista e confere as licenças de tudo o que o Quark Notes usa.

Lê as dependências dos dois workspaces Rust (`cargo metadata`, todas as
plataformas, inclusive as de teste e de build), as do frontend que vão para o
app (`pnpm licenses list --prod`) e os modelos que o app baixa (os `repo:` dos
arquivos `model.rs`). Escreve `docs/LICENCAS.md`.

    ./scripts/licencas.py           # reescreve docs/LICENCAS.md
    ./scripts/licencas.py --check   # falha se algo mudou sem revisão

O `--check` falha quando:
- uma dependência tem licença fora da política abaixo, ou nenhuma licença;
- um modelo novo aparece num `model.rs` sem a licença revisada em MODELS;
- `docs/LICENCAS.md` não bate com o que está no repositório.

Só a biblioteca padrão do Python: nada novo para instalar.
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "docs" / "LICENCAS.md"

# Licenças permissivas: podem entrar no app proprietário sem condição além de
# manter o aviso de copyright e o texto da licença.
PERMISSIVE = {
    "MIT", "MIT-0", "Apache-2.0", "BSD-1-Clause", "BSD-2-Clause", "BSD-3-Clause",
    "ISC", "Zlib", "0BSD", "Unlicense", "CC0-1.0", "BSL-1.0", "Unicode-3.0",
    "CDLA-Permissive-2.0", "blessing", "WTFPL", "OFL-1.1",
    "Apache-2.0 WITH LLVM-exception",
}
# Copyleft fraco, por arquivo ou por módulo: pode ser usado sem mudar a licença
# do app, desde que os arquivos dessas bibliotecas, se alterados, sejam
# publicados, e que o app diga onde está o código-fonte delas (a EPL-2.0 pede
# isso também sem alteração; ver docs/AVISOS-DE-TERCEIROS.md).
WEAK = {"MPL-2.0", "MPL-2.0+", "EPL-2.0"}

# Pacotes que não declaram licença no package.json, mas trazem o arquivo da
# licença. A licença foi lida nesse arquivo, à mão; a versão faz parte da
# chave, então uma versão nova volta a falhar até ser lida de novo.
REVIEWED = {
    ("khroma", "2.1.0"): "MIT",  # arquivo license: The MIT License, © Fabio Spampinato, Andrew Maney
}
# Copyleft forte: só o motor (engine/), que já é GPL-3.0-only, pode usar.
STRONG = {"GPL-2.0-only", "GPL-2.0-or-later", "GPL-3.0-only", "GPL-3.0-or-later",
          "LGPL-2.1-only", "LGPL-2.1-or-later", "LGPL-3.0-only", "LGPL-3.0-or-later",
          "AGPL-3.0-only", "AGPL-3.0-or-later"}

# Modelos que o app baixa, com a licença lida no cartão do repositório no
# Hugging Face (ou na versão publicada no GitHub). Um repositório novo num
# model.rs faz o --check falhar até
# entrar aqui, revisado.
MODELS = {
    "Qwen/Qwen3-1.7B-GGUF": ("Apache-2.0", "Pergunte às notas, tradução e assistente (Mínimo)"),
    "Qwen/Qwen3-4B-GGUF": ("Apache-2.0", "Pergunte às notas, tradução e assistente (Qwen3 4B, opcional)"),
    "Qwen/Qwen3-8B-GGUF": ("Apache-2.0", "Pergunte às notas, tradução e assistente (Completo)"),
    # Read on the model cards on 2026-12-15 (license: apache-2.0, no access
    # terms); the GGUF files are ggml-org's conversion of google/gemma-4-*-it.
    "ggml-org/gemma-4-E2B-it-GGUF": ("Apache-2.0", "Pergunte às notas, tradução e assistente (Leve, Gemma 4 E2B)"),
    "ggml-org/gemma-4-E4B-it-GGUF": ("Apache-2.0", "Pergunte às notas, tradução e assistente (Padrão, Gemma 4 E4B)"),
    # Read on the card at the pinned commit (license: apache-2.0), and
    # printed by the medicao workflow; ggml-org's conversion of
    # google/embeddinggemma-2.
    "ggml-org/embeddinggemma-2-GGUF": ("Apache-2.0", "Busca semântica (Padrão, EmbeddingGemma 2)"),
    "intfloat/multilingual-e5-small": ("MIT", "Busca semântica (Compatível, e5-small)"),
    "ggerganov/whisper.cpp": ("MIT", "Ditado e transcrição (Whisper)"),
    "ggml-org/whisper-vad": ("MIT", "Detecção de voz antes da transcrição (Silero)"),
    # Not on Hugging Face (blocked here): sherpa-onnx's GitHub release of
    # 3D-Speaker's CAM++ (both Apache-2.0, read on 2026-12-16 in the
    # release and in 3D-Speaker's LICENSE; no access terms).
    "k2-fsa/sherpa-onnx": ("Apache-2.0", "Separar vozes nas reuniões (CAM++ do 3D-Speaker, versão publicada no GitHub)"),
}
MODEL_FILES = ["crates/qn-ask/src/model.rs", "crates/qn-semantic/src/model.rs",
               "crates/qn-voice/src/model.rs"]

# Projetos de que o app tira ideias, sem código (fase 20 do plano).
INSPIRATION = [
    ("[Meetily](https://github.com/Zackriya-Solutions/meetily), da Zackriya Solutions", "MIT",
     "Gravação, transcrição e resumo de reuniões no próprio computador"),
    ("[OpenWhispr](https://github.com/OpenWhispr/openwhispr)", "MIT",
     "Atalho global de ditado, que escreve em qualquer app"),
]

# Programas compilados do código-fonte e embutidos no instalador, que não
# aparecem como pacote em nenhum gerenciador.
NATIVE = [
    ("llama.cpp (llama-server)", "MIT", "Roda os modelos Qwen e Gemma; compilado por scripts/stage-llama.sh num commit fixado"),
    ("whisper.cpp", "MIT", "Transcrição; compilado pelo crate whisper-rs-sys"),
    ("SQLCipher", "BSD-3-Clause", "Cofre cifrado; compilado pelo crate libsqlite3-sys"),
    ("OpenSSL", "Apache-2.0", "Primitivas do SQLCipher; compilado pelo crate openssl-src"),
]


def spdx_terms(expr: str) -> list[list[str]]:
    """Uma expressão SPDX como lista de alternativas (OR) de conjuntos (AND).

    Aceita as grafias antigas com "/" no lugar de OR. Parênteses só agrupam:
    (A OR B) AND C vira [[A, C], [B, C]].
    """
    expr = expr.replace("/", " OR ").strip()
    tokens = re.findall(r"\(|\)|[^\s()]+(?:\s+WITH\s+[^\s()]+)?", expr)

    def parse(i: int) -> tuple[list[list[str]], int]:
        alts: list[list[str]] = []
        cur: list[list[str]] = [[]]
        while i < len(tokens):
            t = tokens[i]
            if t == "(":
                sub, i = parse(i + 1)
                cur = [a + b for a in cur for b in sub]
            elif t == ")":
                return alts + cur, i + 1
            elif t.upper() == "OR":
                alts += cur
                cur = [[]]
                i += 1
                continue
            elif t.upper() == "AND":
                pass
            else:
                cur = [a + [t] for a in cur]
            if t != "(":
                i += 1
        return alts + cur, i

    return parse(0)[0]


def verdict(expr: str | None, gpl_ok: bool) -> tuple[str, str]:
    """('ok' | 'fraca' | 'recusada', a alternativa escolhida)."""
    if not expr:
        return "recusada", "sem licença"
    best = None
    for terms in spdx_terms(expr):
        if all(t in PERMISSIVE for t in terms):
            return "ok", " AND ".join(terms)
        if all(t in PERMISSIVE | WEAK for t in terms):
            best = best or ("fraca", " AND ".join(terms))
        elif gpl_ok and all(t in PERMISSIVE | WEAK | STRONG for t in terms):
            best = best or ("ok", " AND ".join(terms))
    return best or ("recusada", expr)


def cargo(dir_: Path) -> list[tuple[str, str, str | None]]:
    out = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked"],
        cwd=dir_, check=True, capture_output=True, text=True,
    ).stdout
    meta = json.loads(out)
    members = set(meta["workspace_members"])
    return sorted(
        (p["name"], p["version"], p.get("license"))
        for p in meta["packages"] if p["id"] not in members
    )


def pnpm() -> list[tuple[str, str, str | None]]:
    out = subprocess.run(
        ["pnpm", "licenses", "list", "--json", "--prod"],
        cwd=ROOT, check=True, capture_output=True, text=True,
    ).stdout
    found = []
    for license_, pkgs in json.loads(out).items():
        for p in pkgs:
            for v in p.get("versions", [p.get("version", "?")]):
                lic = None if license_ == "Unknown" else license_
                found.append((p["name"], v, lic or REVIEWED.get((p["name"], v))))
    return sorted(found)


def model_repos() -> set[str]:
    repos = set()
    for f in MODEL_FILES:
        text = (ROOT / f).read_text(encoding="utf-8")
        # Só as constantes do app: os testes usam repositórios de mentira.
        text = text.split("#[cfg(test)]")[0]
        repos |= set(re.findall(r'repo:\s*"([^"]+)"', text))
        for const in re.findall(r'const \w+_REPO: &str = "([^"]+)"', text):
            repos.add(const)
    return repos


def section(title: str, pkgs, gpl_ok: bool, problems: list[str]) -> list[str]:
    by: dict[str, list[str]] = defaultdict(list)
    weak = []
    for name, version, lic in pkgs:
        v, chosen = verdict(lic, gpl_ok)
        if v == "recusada":
            problems.append(f"{title}: {name} {version} ({lic or 'sem licença'})")
        if v == "fraca":
            weak.append(f"`{name}` {version}")
        by[chosen].append(f"{name} {version}")
    lines = [f"### {title}", "", f"{len(pkgs)} pacotes.", "",
             "| Licença usada | Pacotes |", "|---|---:|"]
    for lic, names in sorted(by.items(), key=lambda kv: (-len(kv[1]), kv[0])):
        lines.append(f"| {lic} | {len(names)} |")
    lines.append("")
    if weak:
        lines += ["Copyleft fraco (MPL-2.0 ou EPL-2.0): " + ", ".join(weak) + ".", ""]
    lines += ["<details><summary>Lista completa</summary>", ""]
    for lic, names in sorted(by.items()):
        lines.append(f"- **{lic}:** " + ", ".join(names))
    lines += ["", "</details>", ""]
    return lines


def render() -> tuple[str, list[str]]:
    problems: list[str] = []
    missing = sorted(model_repos() - MODELS.keys())
    for repo in missing:
        problems.append(f"modelo sem licença revisada em scripts/licencas.py: {repo}")

    lines = [
        "# Licenças de terceiros",
        "",
        "Gerado por `scripts/licencas.py`; não edite à mão. O portão (`scripts/check.sh`)",
        "falha se uma dependência nova tiver licença fora da política, se um modelo novo",
        "entrar sem revisão ou se este arquivo ficar desatualizado.",
        "",
        "## Política",
        "",
        "- O app é proprietário; o motor (`engine/`) é GPL-3.0-only.",
        "- **Permitidas no app:** licenças permissivas (MIT, Apache-2.0, BSD, ISC, Zlib,",
        "  Unicode, CC0, BSL-1.0, Unlicense, OFL para fontes e afins). Quando um pacote",
        "  oferece várias licenças, vale a primeira permissiva da lista.",
        "- **Permitidas com cuidado:** MPL-2.0 e EPL-2.0, copyleft por arquivo ou módulo.",
        "  Usar sem alterar não muda a licença do app; um arquivo dessas bibliotecas que",
        "  for alterado precisa ser publicado, e o app diz onde está o código-fonte delas",
        "  (`docs/AVISOS-DE-TERCEIROS.md`).",
        "- **Lidas à mão:** um pacote sem licença no `package.json` entra só com a licença",
        "  lida no arquivo que ele traz, por versão (`REVIEWED` no script).",
        "- **Só no motor:** GPL e LGPL. No app, uma dependência assim faz o portão falhar.",
        "- **Recusadas:** pacote sem licença declarada e qualquer licença fora destas listas.",
        "",
        "## Modelos que o app baixa",
        "",
        "Nenhum modelo vem no instalador: cada um é baixado só quando você escolhe, de um",
        "commit fixado no Hugging Face ou de uma versão publicada no GitHub, e conferido",
        "pelo SHA-256 antes de ser usado.",
        "",
        "| Repositório | Licença | Para quê |",
        "|---|---|---|",
    ]
    for repo, (lic, use) in sorted(MODELS.items()):
        lines.append(f"| `{repo}` | {lic} | {use} |")
    lines += ["", "## Programas compilados no instalador", "",
              "| Programa | Licença | Papel |", "|---|---|---|"]
    for name, lic, use in NATIVE:
        lines.append(f"| {name} | {lic} | {use} |")
    # Projects the app takes ideas from but no code: they are credited
    # here, on the credits page, and in the README.
    lines += ["", "## Ideias de outros projetos", "",
              "Nenhum código destes projetos entra no app; usamos as ideias, com o crédito.", "",
              "| Projeto | Licença | O que inspirou |", "|---|---|---|"]
    for name, lic, use in INSPIRATION:
        lines.append(f"| {name} | {lic} | {use} |")
    lines += ["", "## Dependências", ""]
    lines += section("App em Rust (workspace da raiz)", cargo(ROOT), False, problems)
    lines += section("Motor (engine/, GPL-3.0-only)", cargo(ROOT / "engine"), True, problems)
    lines += section("Frontend (dependências que vão para o app)", pnpm(), False, problems)
    return "\n".join(lines).rstrip() + "\n", problems


def main() -> int:
    check = "--check" in sys.argv[1:]
    text, problems = render()
    for p in problems:
        print("licença:", p, file=sys.stderr)
    if check:
        current = OUT.read_text(encoding="utf-8") if OUT.exists() else ""
        if current != text:
            print("docs/LICENCAS.md está desatualizado: rode ./scripts/licencas.py", file=sys.stderr)
            return 1
    else:
        OUT.write_text(text, encoding="utf-8")
    if problems:
        return 1
    print("licenças em ordem")
    return 0


if __name__ == "__main__":
    sys.exit(main())
