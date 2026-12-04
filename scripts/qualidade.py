#!/usr/bin/env python3
"""Portão de qualidade do código: duplicação e comentários.

Código repetido e funções sem explicação não quebram nada hoje, mas
com o tempo fazem um código difícil de manter. Este script vigia as
duas coisas na CI (pelo scripts/check.sh):

    python3 scripts/qualidade.py duplicacao              # confere
    python3 scripts/qualidade.py duplicacao --atualizar  # regrava a linha de base
    python3 scripts/qualidade.py comentarios             # confere
    python3 scripts/qualidade.py comentarios --atualizar # regrava a linha de base

Duplicação, duas regras:
  1. Catraca: as linhas duplicadas de cada linguagem (medidas pelo jscpd)
     não podem passar do que está em scripts/qualidade-base.json. Quem
     tira repetição baixa o número com --atualizar; ele nunca sobe sozinho.
  2. Código novo: um trecho repetido em que um dos lados é todo feito de
     linhas que a mudança acrescentou reprova, mesmo abaixo da catraca.
     Copiar código que já existe é o caso mais comum de duplicação nova.

Comentários, também duas regras:
  1. Catraca: o total de funções sem comentário no código todo não sobe
     (o código antigo ganha os comentários aos poucos; --atualizar trava
     cada avanço).
  2. Código novo: toda função nova (ou cuja assinatura mudou) precisa de
     um comentário logo acima, dizendo o que ela faz. Ficam de fora os testes
(o nome do teste já diz o que ele prova) e os métodos de `impl Trait for
Tipo` em Rust (o trait já documenta o método).

"Mudança" é a diferença para a base: QN_BASE (a CI passa o commit base
do PR) ou, sem ela, o ponto em que o ramo saiu de origin/main. Sem base
nenhuma, só a catraca roda.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASELINE = ROOT / "scripts" / "qualidade-base.json"

# Onde vive o código do app. O motor (engine/) é outro projeto, GPL, com
# portão próprio; o que é gerado (pkg/, dist/, target/) não é escrito à mão.
SCAN_DIRS = ["crates", "apps/desktop/src", "apps/desktop/src-tauri/src", "apps/desktop/src-tauri/tests", "apps/desktop/scripts"]
JSCPD_FORMATS = "rust,typescript,tsx,javascript"
JSCPD_IGNORE = "**/node_modules/**,**/dist/**,**/target/**,**/pkg/**,**/*.d.mts,**/*.d.ts"
# Os mínimos padrão do jscpd: 5 linhas e 50 símbolos repetidos.
JSCPD_MIN_LINES = "5"
JSCPD_MIN_TOKENS = "50"

CODE_SUFFIXES = (".rs", ".ts", ".tsx", ".mjs")


# --- Base e linhas acrescentadas -------------------------------------------


def git(*args: str) -> str:
    """Roda git na raiz do repositório e devolve a saída."""
    return subprocess.run(["git", *args], cwd=ROOT, check=True, capture_output=True, text=True).stdout


def find_base() -> str | None:
    """O commit contra o qual a mudança é medida, ou None se não houver."""
    base = os.environ.get("QN_BASE", "").strip()
    if base and set(base) != {"0"}:  # um push que cria o ramo manda zeros
        try:
            git("cat-file", "-e", base + "^{commit}")
            return base
        except subprocess.CalledProcessError:
            sys.exit(f"QN_BASE={base} não está neste clone (falta fetch-depth: 0 no checkout?).")
    try:
        return git("merge-base", "HEAD", "origin/main").strip() or None
    except subprocess.CalledProcessError:
        return None


def parse_added(diff: str) -> dict[str, set[int]]:
    """Lê um `git diff -U0` e devolve, por arquivo, as linhas acrescentadas."""
    added: dict[str, set[int]] = {}
    path: str | None = None
    for line in diff.splitlines():
        if line.startswith("+++ "):
            target = line[4:]
            path = target[2:] if target.startswith("b/") else None  # /dev/null: arquivo apagado
            continue
        m = re.match(r"@@ -\S+ \+(\d+)(?:,(\d+))? @@", line)
        if m and path:
            start, count = int(m.group(1)), int(m.group(2) or "1")
            added.setdefault(path, set()).update(range(start, start + count))
    return added


def added_lines(base: str) -> dict[str, set[int]]:
    """Linhas acrescentadas desde a base, contando a árvore de trabalho e os
    arquivos novos ainda fora do git (para a checagem local valer antes do commit)."""
    added = parse_added(git("diff", "-U0", "--no-color", "--no-ext-diff", "-M", base, "--"))
    for path in git("ls-files", "--others", "--exclude-standard").splitlines():
        if path.endswith(CODE_SUFFIXES):
            n = len((ROOT / path).read_text(encoding="utf-8", errors="replace").splitlines())
            added[path] = set(range(1, n + 1))
    return added


# --- Duplicação --------------------------------------------------------------


@dataclass(frozen=True)
class Side:
    """Um dos dois lados de um trecho repetido."""

    path: str
    start: int
    end: int


@dataclass(frozen=True)
class Clone:
    """Um trecho que o jscpd achou em dois lugares."""

    fmt: str
    lines: int
    a: Side
    b: Side


def run_jscpd() -> tuple[dict[str, int], list[Clone]]:
    """Roda o jscpd e devolve as linhas duplicadas por linguagem e os trechos."""
    exe = ROOT / "node_modules" / ".bin" / "jscpd"
    if not exe.exists():
        sys.exit("jscpd não está instalado: rode `pnpm install` na raiz.")
    with tempfile.TemporaryDirectory() as out:
        dirs = [d for d in SCAN_DIRS if (ROOT / d).is_dir()]
        subprocess.run(
            [str(exe), "--silent", "--absolute", "--reporters", "json", "--output", out,
             "--format", JSCPD_FORMATS, "--ignore", JSCPD_IGNORE,
             "--min-lines", JSCPD_MIN_LINES, "--min-tokens", JSCPD_MIN_TOKENS, *dirs],
            cwd=ROOT, check=True, stdout=subprocess.DEVNULL,
        )
        report = json.loads((Path(out) / "jscpd-report.json").read_text(encoding="utf-8"))
    return read_report(report)


def read_report(report: dict) -> tuple[dict[str, int], list[Clone]]:
    """Separa do relatório do jscpd o que os portões usam."""
    totals = {fmt: s["duplicatedLines"] for fmt, s in report["statistics"]["formats"].items()}

    def side(f: dict) -> Side:
        path = Path(f["name"])
        rel = path.relative_to(ROOT).as_posix() if path.is_absolute() else path.as_posix()
        return Side(rel, f["start"], f["end"])

    clones = [Clone(d["format"], d["lines"], side(d["firstFile"]), side(d["secondFile"])) for d in report["duplicates"]]
    return totals, clones


def over_baseline(totals: dict[str, int], baseline: dict[str, int]) -> list[str]:
    """As linguagens cujas linhas duplicadas passaram da linha de base."""
    return [
        f"{fmt}: {n} linhas duplicadas, a base é {baseline.get(fmt, 0)}"
        for fmt, n in sorted(totals.items())
        if n > baseline.get(fmt, 0)
    ]


def new_clones(clones: list[Clone], added: dict[str, set[int]]) -> list[Clone]:
    """Os trechos repetidos em que um dos lados é todo código novo."""

    def is_new(s: Side) -> bool:
        lines = added.get(s.path, set())
        return all(n in lines for n in range(s.start, s.end + 1))

    return [c for c in clones if is_new(c.a) or is_new(c.b)]


def load_baseline() -> dict:
    """A linha de base gravada, ou vazia se o arquivo ainda não existe."""
    return json.loads(BASELINE.read_text(encoding="utf-8")) if BASELINE.exists() else {}


def save_baseline(key: str, value: object) -> None:
    """Regrava uma das medidas da linha de base, deixando as outras como estão."""
    data = load_baseline()
    data[key] = value
    BASELINE.write_text(json.dumps(data, indent=2, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")


def duplicacao(update: bool) -> int:
    """Confere (ou regrava) a duplicação; devolve o código de saída."""
    totals, clones = run_jscpd()
    if update:
        save_baseline("duplicacao", dict(sorted(totals.items())))
        print(f"Linha de base da duplicação regravada: {totals}")
        return 0
    baseline = load_baseline().get("duplicacao", {})
    problems = over_baseline(totals, baseline)
    base = find_base()
    fresh = new_clones(clones, added_lines(base)) if base else []
    for c in fresh:
        problems.append(
            f"código novo repetido ({c.lines} linhas, {c.fmt}): "
            f"{c.a.path}:{c.a.start}-{c.a.end} e {c.b.path}:{c.b.start}-{c.b.end}"
        )
    if base is None:
        print("Sem base para comparar: só a catraca da duplicação rodou.")
    if problems:
        print("Duplicação:", *problems, sep="\n  ")
        print("Junte o trecho repetido numa função só. Se a repetição for de propósito, "
              "explique no PR e regrave a base com --atualizar.")
        return 1
    lower = [f for f, n in totals.items() if n < baseline.get(f, 0)]
    print(f"Duplicação em ordem: {totals} (base {baseline}).")
    if lower:
        print(f"Caiu em {', '.join(sorted(lower))}: rode --atualizar para baixar a base e travar o ganho.")
    return 0


# --- Comentários -----------------------------------------------------------

RUST_FN = re.compile(r'^\s*(?:pub(?:\([^)]*\))?\s+)?(?:(?:const|async|unsafe|extern\s+"[^"]*")\s+)*fn\s+(\w+)')
TS_FN = re.compile(r"^(?:export\s+)?(?:default\s+)?(?:async\s+)?function\s*\*?\s*(\w+)")
TS_ARROW = re.compile(r"^(?:export\s+)?const\s+(\w+)\s*(?::[^=]+)?=\s*(?:async\s*)?(?:\((?:.*=>|[\s{\[]*$)|\w+\s*=>|function\b)")
# `#[test]`, `#[tokio::test]`, `#[rstest]` e as ajudas só de teste, `#[cfg(test)]`.
RUST_TEST_ATTR = re.compile(r"#\[(?:(?:\w+::)*\w*test\b|cfg\(test\))")


def indent(line: str) -> int:
    """Quantos espaços abrem a linha."""
    return len(line) - len(line.lstrip(" \t"))


def has_comment_above(lines: list[str], i: int) -> bool:
    """Se há um comentário colado acima da linha i (atributos no meio contam)."""
    j = i - 1
    while j >= 0:
        s = lines[j].strip()
        if s.startswith("#[") or s.startswith("#!["):  # atributo Rust
            j -= 1
            continue
        if s.endswith(")]"):  # fim de um atributo em várias linhas: sobe até o `#[`
            k = j - 1
            while k >= 0 and j - k < 20 and lines[k].strip() and not lines[k].strip().startswith("#["):
                k -= 1
            if k >= 0 and lines[k].strip().startswith("#["):
                j = k - 1
                continue
        return s.startswith("//") or s.endswith("*/") or s.startswith("/*") or s.startswith("*")
    return False


def enclosing(lines: list[str], i: int) -> list[tuple[int, str]]:
    """Os cabeçalhos dos blocos que envolvem a linha i, do mais perto ao mais longe."""
    chain = []
    level = indent(lines[i])
    j = i - 1
    while j >= 0 and level > 0:
        s = lines[j].strip()
        if s and indent(lines[j]) < level and not s.startswith(("//", "#[", "*", "/*", "}", ")", "]")):
            if s == "{" or s.startswith("where"):  # `impl ... where ... {`: o cabeçalho está mais acima
                level = indent(lines[j]) + 1
                j -= 1
                continue
            chain.append((j, s))
            level = indent(lines[j])
        j -= 1
    return chain


def rust_skip(lines: list[str], i: int) -> bool:
    """Funções Rust que não precisam de comentário: testes e métodos de trait."""
    k = i - 1
    while k >= 0 and lines[k].strip().startswith("#["):
        if RUST_TEST_ATTR.match(lines[k].strip()):
            return True
        k -= 1
    for j, head in enclosing(lines, i):
        if head.startswith("macro_rules!") or re.match(r"(pub(\([^)]*\))?\s+)?mod tests\b", head):
            return True
        if j > 0 and lines[j - 1].strip().startswith("#[cfg(test)]"):
            return True
        if re.match(r"(unsafe\s+)?impl\b.*\sfor\s", head):
            return True
    return False


def is_test_file(path: str) -> bool:
    """Arquivos só de teste, onde o nome de cada teste já basta."""
    p = "/" + path
    return (
        "/tests/" in p or "/benches/" in p or "/src/test/" in p
        or re.search(r"\.test\.(ts|tsx|mjs)$", path) is not None
        or path.endswith((".d.ts", ".d.mts"))
    )


def functions(path: str, lines: list[str]) -> list[tuple[int, str]]:
    """As funções (linha começando em 1, nome) que pedem comentário no arquivo."""
    found = []
    for i, line in enumerate(lines):
        if path.endswith(".rs"):
            m = RUST_FN.match(line)
            if m and not rust_skip(lines, i):
                found.append((i + 1, m.group(1)))
        else:
            # No TypeScript, só o que fica no topo do arquivo: as funções de
            # dentro de um componente são detalhes dele.
            m = TS_FN.match(line) or TS_ARROW.match(line)
            if m:
                found.append((i + 1, m.group(1)))
    return found


def missing_comments(path: str, text: str, added: set[int]) -> list[tuple[int, str]]:
    """As funções novas do arquivo sem comentário acima."""
    if is_test_file(path):
        return []
    lines = text.splitlines()
    return [(n, name) for n, name in functions(path, lines) if n in added and not has_comment_above(lines, n - 1)]


def in_scope(path: str) -> bool:
    """Se o arquivo é código do app que os portões olham."""
    return path.endswith(CODE_SUFFIXES) and any(path.startswith(d + "/") for d in SCAN_DIRS) and "/pkg/" not in path


def count_missing() -> int:
    """Quantas funções do código todo estão sem comentário acima."""
    files = git("ls-files", "--cached", "--others", "--exclude-standard", "--", *SCAN_DIRS).splitlines()
    total = 0
    for path in files:
        if in_scope(path) and (ROOT / path).is_file():
            text = (ROOT / path).read_text(encoding="utf-8", errors="replace")
            total += len(missing_comments(path, text, set(range(1, len(text.splitlines()) + 1))))
    return total


def comentarios(update: bool) -> int:
    """Confere (ou regrava) os comentários das funções; devolve o código de saída."""
    total = count_missing()
    if update:
        save_baseline("funcoes_sem_comentario", total)
        print(f"Linha de base dos comentários regravada: {total} funções sem comentário.")
        return 0
    ceiling = load_baseline().get("funcoes_sem_comentario", 0)
    problems = []
    if total > ceiling:
        problems.append(f"{total} funções sem comentário no código todo, a base é {ceiling}")
    base = find_base()
    if base is None:
        print("Sem base para comparar: só a catraca dos comentários rodou.")
    else:
        for path, lines in sorted(added_lines(base).items()):
            if in_scope(path) and (ROOT / path).is_file():
                text = (ROOT / path).read_text(encoding="utf-8", errors="replace")
                problems += [f"{path}:{n} {name}" for n, name in missing_comments(path, text, lines)]
    if problems:
        print("Funções sem comentário acima (diga em uma ou duas linhas o que fazem):",
              *problems, sep="\n  ")
        return 1
    print(f"Comentários em ordem: toda função nova está explicada ({total} antigas ainda sem, base {ceiling}).")
    if total < ceiling:
        print("Menos funções sem comentário que a base: rode --atualizar para travar o ganho.")
    return 0


def main() -> int:
    """Lê o subcomando e roda o portão pedido."""
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="cmd", required=True)
    dup = sub.add_parser("duplicacao", help="confere o código repetido")
    dup.add_argument("--atualizar", action="store_true", help="regrava a linha de base")
    com = sub.add_parser("comentarios", help="confere os comentários das funções")
    com.add_argument("--atualizar", action="store_true", help="regrava a linha de base")
    args = parser.parse_args()
    if args.cmd == "duplicacao":
        return duplicacao(args.atualizar)
    return comentarios(args.atualizar)


if __name__ == "__main__":
    sys.exit(main())
