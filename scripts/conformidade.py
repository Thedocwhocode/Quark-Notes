#!/usr/bin/env python3
"""Confere que o docs/CONFORMIDADE.md aponta para coisas que existem.

    python3 scripts/conformidade.py

O documento de conformidade é a pasta do auditor: cada controle cita os testes,
os arquivos e os documentos que o provam. Se um teste muda de nome ou um
arquivo sai do lugar, o documento passa a apontar para o nada sem ninguém
perceber. Este portão falha nesse caso:

- cada caminho entre crases (`crates/...`, `.github/...`, `deny.toml`) existe;
- cada link relativo do Markdown (`[x](ARQUIVO.md)`) existe;
- cada nome de teste entre crases (minúsculas com `_`, como
  `nothing_the_app_writes_is_in_clear`) é uma função que existe no código Rust.

Um documento que some, ou que não cita nada, também é erro: a ausência da
evidência nunca conta como "nada a conferir".
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DOC = ROOT / "docs" / "CONFORMIDADE.md"
# Pastas onde moram os testes Rust citados.
CODE_DIRS = ("crates", "apps")

# Um trecho entre crases.
TICKED = re.compile(r"`([^`\n]+)`")
# Um link relativo do Markdown: [texto](alvo), sem esquema nem âncora só.
LINK = re.compile(r"\]\(([^)#\s]+)(?:#[^)]*)?\)")
# Um nome de teste: minúsculas, dígitos e `_`, com pelo menos dois `_`.
TEST_NAME = re.compile(r"^[a-z][a-z0-9]*(?:_[a-z0-9]+){2,}$")
# Um caminho de arquivo do repositório citado entre crases.
PATH_LIKE = re.compile(r"^[A-Za-z0-9_.\-]+(?:/[A-Za-z0-9_.\-]+)+$|^[a-z\-]+\.(?:toml|md|py|sh|yml)$")


def cited(text: str) -> tuple[set[str], set[str], set[str]]:
    """Os nomes de teste, os caminhos e os links que o texto cita."""
    tests: set[str] = set()
    paths: set[str] = set()
    for tick in TICKED.findall(text):
        tick = tick.strip()
        if TEST_NAME.match(tick):
            tests.add(tick)
        elif PATH_LIKE.match(tick):
            paths.add(tick)
    links = {
        target
        for target in LINK.findall(text)
        if "://" not in target and not target.startswith("mailto:")
    }
    return tests, paths, links


def defined_functions() -> set[str]:
    """Os nomes de toda função Rust do repositório (testes incluídos)."""
    found: set[str] = set()
    fn = re.compile(r"\bfn\s+([a-z_][a-z0-9_]*)")
    for top in CODE_DIRS:
        for path in (ROOT / top).rglob("*.rs"):
            if "target" in path.parts or "node_modules" in path.parts:
                continue
            found.update(fn.findall(path.read_text(encoding="utf-8", errors="replace")))
    return found


def problems(text: str, base: Path, functions: set[str]) -> list[str]:
    """O que o texto cita e não existe, uma linha por falta."""
    tests, paths, links = cited(text)
    out: list[str] = []
    if not tests:
        out.append("o documento não cita nenhum teste")
    for name in sorted(tests):
        if name not in functions:
            out.append(f"teste citado que não existe: {name}")
    for rel in sorted(paths):
        if not (ROOT / rel).exists():
            out.append(f"arquivo citado que não existe: {rel}")
    for rel in sorted(links):
        if not (base / rel).resolve().exists():
            out.append(f"link que não leva a lugar nenhum: {rel}")
    return out


def main() -> int:
    """Roda a conferência e diz o resultado."""
    if not DOC.exists():
        print(f"falta {DOC.relative_to(ROOT)}", file=sys.stderr)
        return 1
    found = problems(DOC.read_text(encoding="utf-8"), DOC.parent, defined_functions())
    if found:
        print("Conformidade: o documento aponta para o que não existe:")
        for line in found:
            print(f"  {line}")
        return 1
    print("Conformidade em ordem: todo teste, arquivo e link citado existe.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
