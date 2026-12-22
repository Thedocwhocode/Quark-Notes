#!/usr/bin/env python3
"""Confere que o docs/CONFORMIDADE.md aponta para coisas que existem.

    python3 scripts/conformidade.py

O documento de conformidade é a pasta do auditor: cada controle cita os testes,
os arquivos e os documentos que o provam. Se um teste muda de nome ou um
arquivo sai do lugar, o documento passa a apontar para o nada sem ninguém
perceber. Este portão falha nesse caso:

- cada caminho entre crases (`crates/...`, `.github/...`, `deny.toml`) existe;
  um nome de arquivo solto (`memoria.rs`) só vale se estiver na raiz, então
  uma citação abreviada também falha e pede o caminho completo;
- cada link relativo do Markdown (`[x](ARQUIVO.md)`) existe, e a âncora dele
  (`ARQUIVO.md#secao`, ou `#secao` no próprio documento) é um título que
  existe no arquivo de destino;
- numa evidência (um item de lista, ou o parágrafo que começa com
  "**Evidência.**") que cita um arquivo `.rs`, cada nome entre crases em
  minúsculas (`database`, `nothing_the_app_writes_is_in_clear`) é um teste
  declarado (`#[test]` ou `#[tokio::test]`) num desses arquivos; assim um
  teste renomeado falha mesmo com um `_` só;
- fora das evidências, cada nome de teste entre crases (minúsculas com pelo
  menos dois `_`) é uma função declarada em algum lugar do código Rust;
- uma declaração dentro de comentário ou de texto entre aspas não conta.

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
# Um link do Markdown: [texto](alvo#âncora); o alvo pode faltar (âncora no
# próprio documento).
LINK = re.compile(r"\]\(([^)#\s]*)(?:#([^)\s]*))?\)")
# Um nome de teste: minúsculas, dígitos e `_`, com pelo menos dois `_`.
TEST_NAME = re.compile(r"^[a-z][a-z0-9]*(?:_[a-z0-9]+){2,}$")
# Um caminho de arquivo do repositório citado entre crases.
# Um nome solto com extensão de código ou de documento conta como caminho a
# partir da raiz.
PATH_LIKE = re.compile(
    r"^[A-Za-z0-9_.\-]+(?:/[A-Za-z0-9_.\-]+)+$"
    r"|^[A-Za-z0-9_\-]+(?:\.[A-Za-z0-9_\-]+)*\."
    r"(?:rs|ts|tsx|js|mjs|cjs|css|html|svg|png|toml|md|py|sh|yml|yaml|json|lock|sql|txt|csl|typ)$"
)
# Um nome em minúsculas, como os de teste e de passo do CI.
IDENT = re.compile(r"^[a-z][a-z0-9_]*$")
# Um teste Rust declarado: o atributo, outros atributos depois e a função.
TEST_FN = re.compile(
    r"#\[(?:tokio::)?test\b[^\]]*\]\s*(?:#\[[^\]]*\]\s*)*"
    r"(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+([a-z_][a-z0-9_]*)"
)
# Um título do Markdown.
HEADING = re.compile(r"^#{1,6}\s+(.+?)\s*#*\s*$", re.MULTILINE)


def cited(text: str) -> tuple[set[str], set[str], set[tuple[str, str]]]:
    """Os nomes de teste, os caminhos e os links (alvo, âncora) que o texto cita."""
    tests: set[str] = set()
    paths: set[str] = set()
    for tick in TICKED.findall(text):
        tick = tick.strip()
        if TEST_NAME.match(tick):
            tests.add(tick)
        elif PATH_LIKE.match(tick):
            paths.add(tick)
    links = {
        (target, anchor)
        for target, anchor in LINK.findall(text)
        if "://" not in target and not target.startswith("mailto:") and (target or anchor)
    }
    return tests, paths, links


def slugs(markdown: str) -> set[str]:
    """As âncoras que o GitHub dá aos títulos do texto: minúsculas, sem
    pontuação, espaços viram hífens, e um título repetido ganha -1, -2..."""
    seen: dict[str, int] = {}
    out: set[str] = set()
    for title in HEADING.findall(markdown):
        # Um link no título conta pelo texto dele; crases e ênfase somem.
        title = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", title)
        slug = re.sub(r"[^\w\- ]", "", title.lower()).replace(" ", "-")
        n = seen.get(slug, 0)
        seen[slug] = n + 1
        out.add(slug if n == 0 else f"{slug}-{n}")
    return out


def code_only(source: str) -> str:
    """O código Rust sem comentários nem literais de texto ou de caractere,
    para que só declarações de verdade contem. Os tempos de vida (`'a`)
    ficam como estão."""
    out: list[str] = []
    i, n = 0, len(source)
    while i < n:
        c = source[i]
        if source.startswith("//", i):
            end = source.find("\n", i)
            i = n if end < 0 else end
        elif source.startswith("/*", i):
            # Comentários de bloco podem se aninhar em Rust.
            depth, i = 1, i + 2
            while i < n and depth:
                if source.startswith("/*", i):
                    depth, i = depth + 1, i + 2
                elif source.startswith("*/", i):
                    depth, i = depth - 1, i + 2
                else:
                    i += 1
        elif (raw := RAW.match(source, i)) and not (i and (source[i - 1].isalnum() or source[i - 1] == "_")):
            # Texto cru (`r"..."`, `br#"..."#`, `cr"..."`): termina nas
            # aspas seguidas do mesmo número de `#`.
            hashes = raw.group(1)
            end = source.find('"' + hashes, raw.end())
            i = n if end < 0 else end + 1 + len(hashes)
            out.append('""')
        elif c == '"':
            i += 1
            while i < n and source[i] != '"':
                i += 2 if source[i] == "\\" else 1
            i += 1
            out.append('""')
        elif c == "'" and (source.startswith("\\", i + 1) or (i + 2 < n and source[i + 2] == "'")):
            end = source.find("'", i + 2 if source[i + 1] != "\\" else i + 3)
            i = n if end < 0 else end + 1
            out.append("' '")
        else:
            out.append(c)
            i += 1
    return "".join(out)


FN = re.compile(r"\bfn\s+([a-z_][a-z0-9_]*)")
# O começo de um texto cru, com o prefixo de bytes ou de C se houver.
RAW = re.compile(r'[bc]?r(#*)"')


def evidence_units(text: str) -> list[str]:
    """Os trechos de evidência: cada item de lista e cada parágrafo que
    começa com "**Evidência.**", até o próximo item ou a próxima linha em
    branco."""
    units: list[str] = []
    current: list[str] | None = None
    for line in text.splitlines():
        if line.startswith("- ") or line.startswith("**Evidência.**"):
            if current:
                units.append("\n".join(current))
            current = [line]
        elif not line.strip() or line.startswith(("#", "|")):
            if current:
                units.append("\n".join(current))
            current = None
        elif current is not None:
            current.append(line)
    if current:
        units.append("\n".join(current))
    return units


def tests_in(rel: str) -> set[str]:
    """Os testes declarados no arquivo Rust `rel` (vazio se ele não existe)."""
    path = ROOT / rel
    if not path.is_file():
        return set()
    return set(TEST_FN.findall(code_only(path.read_text(encoding="utf-8", errors="replace"))))


def evidence_problems(text: str) -> list[str]:
    """Cada nome citado numa evidência que cita arquivos `.rs` precisa ser
    um teste declarado num desses arquivos."""
    out: list[str] = []
    for unit in evidence_units(text):
        ticks = [tick.strip() for tick in TICKED.findall(unit)]
        files = [tick for tick in ticks if tick.endswith(".rs") and PATH_LIKE.match(tick)]
        if not files:
            continue
        declared = set().union(*(tests_in(f) for f in files))
        for tick in ticks:
            if IDENT.match(tick) and tick not in declared:
                out.append(f"teste citado que não está em {', '.join(files)}: {tick}")
    return out


def defined_functions() -> set[str]:
    """Os nomes de toda função Rust declarada no repositório (testes
    incluídos), sem contar o que está em comentário ou entre aspas."""
    found: set[str] = set()
    for top in CODE_DIRS:
        for path in (ROOT / top).rglob("*.rs"):
            if "target" in path.parts or "node_modules" in path.parts:
                continue
            found.update(FN.findall(code_only(path.read_text(encoding="utf-8", errors="replace"))))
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
    out.extend(evidence_problems(text))
    for rel, anchor in sorted(links):
        target = (base / rel).resolve() if rel else None
        if target is not None and not target.exists():
            out.append(f"link que não leva a lugar nenhum: {rel}")
            continue
        # A âncora só é conferida em Markdown, onde os títulos dão as âncoras.
        if anchor and (target is None or target.suffix == ".md"):
            heads = slugs(text if target is None else target.read_text(encoding="utf-8"))
            if anchor.lower() not in heads:
                out.append(f"âncora que não existe: {rel}#{anchor}")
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
