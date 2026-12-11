#!/usr/bin/env python3
"""Portão de qualidade do código: duplicação, comentários e código morto.

Código repetido e funções sem explicação não quebram nada hoje, mas
com o tempo fazem um código difícil de manter. Este script vigia as
duas coisas na CI (pelo scripts/check.sh):

    python3 scripts/qualidade.py duplicacao              # confere
    python3 scripts/qualidade.py duplicacao --atualizar  # regrava a linha de base
    python3 scripts/qualidade.py comentarios             # confere
    python3 scripts/qualidade.py comentarios --atualizar # regrava a linha de base
    python3 scripts/qualidade.py mortas                  # confere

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

Código morto, uma regra com três casos (`mortas`):
  1. Uma função `pub` do Rust que ninguém cita fora da própria definição
     e de comentários (testes contam: um gancho de teste é uso).
  2. Uma chave do objeto `api` de apps/desktop/src/lib/api.ts que nenhum
     arquivo do app (fora os testes) usa.
  3. Um comando registrado no `generate_handler!` do Tauri que nenhum
     arquivo de apps/desktop/src chama pelo nome.
  O que fica morto de propósito vai em "mortas_permitidas" na linha de
  base, cada item com o motivo. Item da lista que voltou a ter uso também
  reprova, para a lista não envelhecer.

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
SCAN_DIRS = ["crates", "compat", "fuzz/fuzz_targets", "fuzz/semear/src", "apps/desktop/src", "apps/desktop/src-tauri/src", "apps/desktop/src-tauri/tests", "apps/desktop/scripts"]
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


# --- Código morto ------------------------------------------------------------

# Uma função `pub` (ou `pub(crate)`, `pub(super)`...) do Rust, com o nome no grupo 1.
RUST_PUB_FN = re.compile(r'^\s*pub(?:\([^)]*\))?\s+(?:(?:const|async|unsafe|extern\s+"[^"]*")\s+)*fn\s+(\w+)')
# O nome logo depois de `fn`, para não contar a definição como uso.
FN_NAME = re.compile(r"\bfn\s+(\w+)")
WORD = re.compile(r"\b\w+\b")
# Uma chave do objeto `api`: dois espaços, o nome e dois-pontos.
API_KEY = re.compile(r"^  (\w+)\s*:")
API_FILE = "apps/desktop/src/lib/api.ts"
TAURI_LIB = "apps/desktop/src-tauri/src/lib.rs"
# Onde o Rust do app vive (o motor, em engine/, tem portão próprio).
RUST_DIRS = ["crates", "compat", "fuzz", "apps/desktop/src-tauri"]
FRONT_DIR = "apps/desktop/src"
FRONT_SUFFIXES = (".ts", ".tsx", ".mjs")


def is_comment(line: str) -> bool:
    """Se a linha é só comentário (`//`, `///`, `//!` ou o miolo de um `/* */`).

    O miolo de um bloco começa com `*` seguido de espaço, ou é só `*` ou `*/`;
    `*x = f()` (desreferência no começo da linha) é código e conta."""
    s = line.strip()
    return s.startswith(("//", "/*", "*/", "* ")) or s == "*"


# Onde uma linha parou: quantos `/* */` seguem abertos, e o que fecha o
# texto entre aspas que segue aberto (None se nenhum) e se esse texto é cru
# (o `r"..."` / `r#"..."#` do Rust, em que `\` não escapa nada).
Scan = tuple[int, str | None, bool]
START: Scan = (0, None, False)
# O começo de um texto cru do Rust: `r"`, `r#"`, `br##"`...
RUST_RAW = re.compile(r'b?r(#*)"')


def _strip_line(line: str, rust: bool, scan: Scan) -> tuple[str, Scan]:
    """O código de uma linha, sem os comentários, e onde ela parou.

    `scan` diz onde a linha de cima parou: dentro de quantos blocos
    `/* */` e dentro de que texto. Texto conta como código (as palavras
    dele ficam) e `//` ou `/*` dentro dele não abrem comentário. No
    TypeScript `'...'` e `"..."` acabam na linha e `` `...` `` pode seguir
    nas de baixo; no Rust `"..."` e o texto cru seguem até fechar, o
    apóstrofo abre um caractere (`'"'`, `'\\n'`) ou é um tempo de vida
    (`'a`), e um `/*` dentro de outro bloco aninha, como o compilador faz."""
    depth, close, raw = scan
    out: list[str] = []
    i, n = 0, len(line)
    while i < n:
        if close is not None:
            if not raw and line[i] == "\\":
                out.append(line[i : i + 2])
                i += 2
            elif line.startswith(close, i):
                out.append(close)
                i += len(close)
                close, raw = None, False
            else:
                out.append(line[i])
                i += 1
            continue
        if depth:
            if line.startswith("*/", i):
                depth -= 1
                i += 2
                if not depth:
                    out.append(" ")
            elif rust and line.startswith("/*", i):
                depth += 1
                i += 2
            else:
                i += 1
            continue
        c = line[i]
        if c == "/" and line.startswith("//", i):
            break
        if c == "/" and line.startswith("/*", i):
            depth = 1
            i += 2
            continue
        if rust and c in "br" and not (i and (line[i - 1].isalnum() or line[i - 1] == "_")):
            m = RUST_RAW.match(line, i)
            if m:
                out.append(m.group())
                i = m.end()
                close, raw = '"' + m.group(1), True
                continue
        if c == "'" and rust:
            # Um caractere: 'x' ou com escape; senão é um tempo de vida.
            if line.startswith("\\", i + 1):
                end = line.find("'", i + 3)
            elif i + 2 < n and line[i + 2] == "'":
                end = i + 2
            else:
                end = -1
            if end >= 0:
                out.append(line[i : end + 1])
                i = end + 1
                continue
            out.append(c)
            i += 1
            continue
        if c == '"' or (not rust and c in "'`"):
            out.append(c)
            i += 1
            close = c
            continue
        out.append(c)
        i += 1
    if close is not None and not rust and close != "`":
        close = None  # no TypeScript só o `` ` `` passa da linha
    return "".join(out), (depth, close, raw)


def strip_comment(line: str, rust: bool = True) -> str:
    """A linha sem o comentário que ela traz: o resto depois de `//` e cada
    trecho `/* ... */` (um `/*` que não fecha na linha corta o resto)."""
    return _strip_line(line, rust, START)[0]


def code_lines(text: str, rust: bool = True) -> list[str]:
    """Cada linha do arquivo só com o código, na mesma ordem e quantidade.

    Tira `//`, `/* */` e o bloco que atravessa linhas: o que fica entre um
    `/*` e o `*/` de linhas abaixo some, e o código depois do `*/` volta a
    contar. Um texto entre aspas que atravessa linhas também é seguido, para
    um `/*` dentro dele não esconder o código de baixo. Uma linha solta que
    é o miolo de um bloco (`* texto`, `*/`) também sai, para trechos
    recortados de um arquivo."""
    out: list[str] = []
    scan = START
    for line in text.splitlines():
        s = line.strip()
        if scan == START and (s.startswith(("* ", "*/")) or s == "*"):
            out.append("")
            continue
        code, scan = _strip_line(line, rust, scan)
        out.append(code)
    return out


def code_words(text: str, rust: bool = True) -> list[str]:
    """As palavras do código de um arquivo, sem os comentários (linhas
    inteiras, o fim de uma linha de código ou blocos de várias linhas) e sem
    o nome de cada função na linha em que ela é definida."""
    words: list[str] = []
    for line in code_lines(text, rust):
        defined = {m.group(1) for m in FN_NAME.finditer(line)}
        words += [w for w in WORD.findall(line) if w not in defined]
    return words


def dead_rust(files: dict[str, str]) -> list[tuple[str, int, str]]:
    """As funções `pub` (arquivo, linha, nome) que nenhum arquivo cita.

    `files` leva caminho -> texto e deve trazer o Rust e o frontend juntos:
    o frontend chama pelo nome as funções que o `#[wasm_bindgen]` exporta.
    """
    used: set[str] = set()
    for path, text in files.items():
        used.update(code_words(text, rust=path.endswith(".rs")))
    dead = []
    for path, text in sorted(files.items()):
        if not path.endswith(".rs"):
            continue
        for i, line in enumerate(text.splitlines()):
            m = RUST_PUB_FN.match(line)
            if m and m.group(1) not in used:
                dead.append((path, i + 1, m.group(1)))
    return dead


def api_keys(text: str) -> list[tuple[int, str]]:
    """As chaves (linha, nome) do objeto `export const api = { ... }`."""
    keys = []
    inside = False
    for i, line in enumerate(text.splitlines()):
        if line.startswith("export const api = {"):
            inside = True
        elif inside and line.startswith("}"):
            break
        elif inside:
            m = API_KEY.match(line)
            if m:
                keys.append((i + 1, m.group(1)))
    return keys


def dead_api_keys(api_text: str, others: dict[str, str]) -> list[tuple[int, str]]:
    """As chaves do `api` que nenhum outro arquivo do app usa.

    Dentro de api.ts também conta, menos o nome da chave na linha que a
    define (uma chave pode chamar outra)."""
    used: set[str] = set()
    for text in others.values():
        used.update(code_words(text, rust=False))
    keys = api_keys(api_text)
    defining = dict(keys)
    for i, line in enumerate(code_lines(api_text, rust=False)):
        words = WORD.findall(line)
        if i + 1 in defining:  # inclui o nome repetido num texto, como em invoke("x")
            words = [w for w in words if w != defining[i + 1]]
        used.update(words)
    return [(n, k) for n, k in keys if k not in used]


def tauri_commands(lib_text: str) -> list[str]:
    """Os comandos registrados no `tauri::generate_handler![...]`."""
    m = re.search(r"generate_handler!\[(.*?)\]", lib_text, re.S)
    if not m:
        return []
    body = "\n".join(l for l in m.group(1).splitlines() if not is_comment(l))
    return [c.split("::")[-1] for c in re.findall(r"[\w:]+", body)]


def dead_commands(lib_text: str, front: dict[str, str]) -> list[str]:
    """Os comandos registrados que o frontend nunca chama pelo nome, entre aspas."""
    called: set[str] = set()
    for text in front.values():
        code = "\n".join(code_lines(text, rust=False))
        called.update(re.findall(r"""["'`](\w+)["'`]""", code))
    return [c for c in tauri_commands(lib_text) if c not in called]


def tracked(dirs: list[str], suffixes: tuple[str, ...]) -> dict[str, str]:
    """Os arquivos do git (e os novos ainda fora dele) nas pastas, com o texto."""
    out = {}
    for path in git("ls-files", "--cached", "--others", "--exclude-standard", "--", *dirs).splitlines():
        if path.endswith(suffixes) and "/pkg/" not in path and (ROOT / path).is_file():
            out[path] = (ROOT / path).read_text(encoding="utf-8", errors="replace")
    return out


def find_dead() -> list[tuple[str, str]]:
    """Todo o código morto do repositório, como (chave da lista, onde está).

    A chave é o que vai em "mortas_permitidas": `rust:nome`, `api:chave`
    ou `comando:nome`."""
    rust = tracked(RUST_DIRS, (".rs",))
    front = tracked([FRONT_DIR], FRONT_SUFFIXES)
    found = [(f"rust:{name}", f"{path}:{n}") for path, n, name in dead_rust({**rust, **front})]
    if API_FILE in front:
        app = {p: t for p, t in front.items() if p != API_FILE and not is_test_file(p)}
        found += [(f"api:{k}", f"{API_FILE}:{n}") for n, k in dead_api_keys(front[API_FILE], app)]
    if TAURI_LIB in rust:
        app = {p: t for p, t in front.items() if not is_test_file(p)}
        found += [(f"comando:{c}", TAURI_LIB) for c in dead_commands(rust[TAURI_LIB], app)]
    return found


def judge_dead(found: list[tuple[str, str]], allowed: dict[str, str]) -> list[str]:
    """Os problemas: código morto fora da lista, e itens da lista sem motivo
    ou que já não estão mortos."""
    problems = [f"{where} {key}" for key, where in found if key not in allowed]
    dead_keys = {key for key, _ in found}
    for key, reason in sorted(allowed.items()):
        if not isinstance(reason, str) or not reason.strip():
            problems.append(f"{key} está na lista sem motivo")
        elif key not in dead_keys:
            problems.append(f"{key} já tem uso: tire da lista mortas_permitidas")
    return problems


def mortas() -> int:
    """Confere o código morto; devolve o código de saída."""
    allowed = load_baseline().get("mortas_permitidas", {})
    found = find_dead()
    problems = judge_dead(found, allowed)
    if problems:
        print("Código morto (ninguém chama):", *problems, sep="\n  ")
        print("Apague o que não tem uso. Se for de propósito (um recurso a caminho), "
              "ponha em mortas_permitidas, em scripts/qualidade-base.json, com o motivo.")
        return 1
    print(f"Código morto em ordem: nada sem uso fora da lista ({len(allowed)} itens permitidos, cada um com motivo).")
    return 0


def main() -> int:
    """Lê o subcomando e roda o portão pedido."""
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="cmd", required=True)
    dup = sub.add_parser("duplicacao", help="confere o código repetido")
    dup.add_argument("--atualizar", action="store_true", help="regrava a linha de base")
    com = sub.add_parser("comentarios", help="confere os comentários das funções")
    com.add_argument("--atualizar", action="store_true", help="regrava a linha de base")
    sub.add_parser("mortas", help="confere o código que ninguém chama")
    args = parser.parse_args()
    if args.cmd == "duplicacao":
        return duplicacao(args.atualizar)
    if args.cmd == "mortas":
        return mortas()
    return comentarios(args.atualizar)


if __name__ == "__main__":
    sys.exit(main())
