#!/usr/bin/env python3
"""Testes do portão de qualidade de scripts/qualidade.py.

    python3 -m unittest scripts/qualidade_test.py
"""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import qualidade as Q  # noqa: E402

DIFF = """\
diff --git a/crates/x/src/a.rs b/crates/x/src/a.rs
--- a/crates/x/src/a.rs
+++ b/crates/x/src/a.rs
@@ -3,0 +4,2 @@ fn old() {
+fn new_one() {}
+fn new_two() {}
@@ -10 +12 @@
+    changed();
diff --git a/gone.rs b/gone.rs
--- a/gone.rs
+++ /dev/null
@@ -1,3 +0,0 @@
-fn gone() {}
diff --git a/novo.ts b/novo.ts
--- /dev/null
+++ b/novo.ts
@@ -0,0 +1,3 @@
+a
+b
+c
"""


class Diff(unittest.TestCase):
    def test_added_lines_per_file(self):
        added = Q.parse_added(DIFF)
        self.assertEqual(added["crates/x/src/a.rs"], {4, 5, 12})
        self.assertEqual(added["novo.ts"], {1, 2, 3})

    def test_a_deleted_file_adds_nothing(self):
        self.assertNotIn("gone.rs", Q.parse_added(DIFF))

    def test_a_pure_deletion_hunk_adds_nothing(self):
        diff = "+++ b/a.rs\n@@ -5,2 +4,0 @@\n-x\n-y\n"
        self.assertEqual(Q.parse_added(diff).get("a.rs", set()), set())


def report(dups, formats):
    return {"statistics": {"formats": {f: {"duplicatedLines": n} for f, n in formats.items()}}, "duplicates": dups}


def dup(a, b, lines=6, fmt="rust"):
    side = lambda s: {"name": s[0], "start": s[1], "end": s[2]}  # noqa: E731
    return {"format": fmt, "lines": lines, "firstFile": side(a), "secondFile": side(b)}


class Duplicacao(unittest.TestCase):
    def test_report_paths_become_relative_to_the_repo(self):
        absolute = str(Q.ROOT / "crates" / "x" / "src" / "a.rs")
        _, clones = Q.read_report(report([dup((absolute, 1, 6), ("crates/y.rs", 10, 15))], {"rust": 12}))
        self.assertEqual(clones[0].a, Q.Side("crates/x/src/a.rs", 1, 6))
        self.assertEqual(clones[0].b, Q.Side("crates/y.rs", 10, 15))

    def test_the_ratchet_fails_only_when_a_language_grows(self):
        self.assertEqual(Q.over_baseline({"rust": 100, "tsx": 10}, {"rust": 100, "tsx": 12}), [])
        self.assertEqual(len(Q.over_baseline({"rust": 101}, {"rust": 100})), 1)
        # Uma linguagem que a base ainda não tem começa em zero.
        self.assertEqual(len(Q.over_baseline({"javascript": 6}, {"rust": 100})), 1)

    def test_a_clone_with_one_side_all_new_is_new_code(self):
        _, clones = Q.read_report(report([dup(("a.rs", 10, 15), ("b.rs", 1, 6))], {}))
        self.assertEqual(Q.new_clones(clones, {"b.rs": set(range(1, 7))}), clones)

    def test_a_clone_touched_only_in_part_is_left_to_the_ratchet(self):
        _, clones = Q.read_report(report([dup(("a.rs", 10, 15), ("b.rs", 1, 6))], {}))
        self.assertEqual(Q.new_clones(clones, {"b.rs": {1, 2, 3}, "a.rs": {15}}), [])
        self.assertEqual(Q.new_clones(clones, {}), [])


RUST = """\
/// Documentada.
pub fn documented() {}

pub(crate) async fn bare() {}

// Comentário comum também vale.
#[inline]
#[allow(
    clippy::too_many_arguments,
    reason = "a assinatura vem de fora"
)]
fn with_attributes() {}

impl Display for Thing {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Ok(())
    }
}

impl<T> From<T> for Wrapper<T>
where
    T: Clone,
{
    fn from(t: T) -> Self {
        Self(t)
    }
}

impl Thing {
    fn inherent(&self) {}
}

#[cfg(not(test))]
fn not_a_test() {}

#[cfg(test)]
mod tests {
    fn helper() {}

    #[test]
    fn it_works() {}
}

#[tokio::test]
async fn a_tokio_test() {}
"""


class ComentariosRust(unittest.TestCase):
    def missing(self, text=RUST):
        lines = set(range(1, len(text.splitlines()) + 1))
        return [name for _, name in Q.missing_comments("crates/x/src/lib.rs", text, lines)]

    def test_functions_without_a_comment_are_listed(self):
        self.assertEqual(self.missing(), ["bare", "inherent", "not_a_test"])

    def test_trait_impls_and_tests_need_none(self):
        missing = self.missing()
        for name in ("fmt", "from", "helper", "it_works", "a_tokio_test"):
            self.assertNotIn(name, missing)

    def test_only_added_lines_count(self):
        text = "fn old() {}\nfn new() {}\n"
        self.assertEqual(Q.missing_comments("crates/x/src/lib.rs", text, {2}), [(2, "new")])

    def test_a_blank_line_breaks_the_comment(self):
        text = "// solto\n\nfn far() {}\n"
        self.assertEqual(self.missing(text), ["far"])

    def test_test_files_are_skipped(self):
        self.assertEqual(Q.missing_comments("crates/x/tests/e2e.rs", "fn bare() {}\n", {1}), [])


TS = """\
/** Documentado. */
export function Documented() {}

export function Bare() {
  const inner = () => 1;
  function nested() {}
}

// Uma seta comentada.
export const arrow = (a: number) => a + 1;

const typed: Handler = async (e) => {};
const multiline = (
  a: number,
) => a;
const props = ({
  a,
}: Props) => a;
export const LIMIT = 12;
const sum = (A + B) * 2;
"""


class ComentariosTs(unittest.TestCase):
    def test_top_level_functions_without_a_comment_are_listed(self):
        lines = set(range(1, len(TS.splitlines()) + 1))
        missing = [name for _, name in Q.missing_comments("apps/desktop/src/x.tsx", TS, lines)]
        self.assertEqual(missing, ["Bare", "typed", "multiline", "props"])

    def test_test_files_are_skipped(self):
        self.assertEqual(Q.missing_comments("apps/desktop/src/x.test.ts", "export function a() {}\n", {1}), [])
        self.assertEqual(Q.missing_comments("apps/desktop/src/test/setup.ts", "export function a() {}\n", {1}), [])


RUST_A = """\
/// Ninguém chama.
pub fn sozinha() {}

pub(crate) async fn usada() {}

// sozinha() aqui é só comentário
pub fn exportada() {}

fn privada() {}

#[cfg(test)]
mod tests {
    #[test]
    fn teste() {
        super::usada();
    }
}
"""

FRONT = """\
// app.exportada() num comentário não conta
canvas.exportada();
"""


class MortasRust(unittest.TestCase):
    def test_pub_fn_cited_nowhere_is_dead(self):
        dead = Q.dead_rust({"crates/x/src/a.rs": RUST_A, "apps/desktop/src/c.ts": FRONT})
        self.assertEqual(dead, [("crates/x/src/a.rs", 2, "sozinha")])

    def test_wasm_export_called_only_from_the_front_counts_as_used(self):
        dead = [n for _, _, n in Q.dead_rust({"crates/x/src/a.rs": RUST_A})]
        self.assertEqual(dead, ["sozinha", "exportada"])

    def test_a_call_in_another_file_counts(self):
        other = "fn main() { x::sozinha(); }\n"
        dead = Q.dead_rust({"crates/x/src/a.rs": RUST_A, "crates/y/src/b.rs": other, "apps/desktop/src/c.ts": FRONT})
        self.assertEqual(dead, [])

    def test_the_definition_line_is_not_a_use(self):
        self.assertEqual(Q.code_words("pub fn sozinha(a: Tipo) {}"), ["pub", "fn", "a", "Tipo"])

    def test_a_deref_at_line_start_is_code(self):
        # `*k = ajuda()` usa `ajuda`; o miolo de um bloco `/* */` não usa nada.
        self.assertIn("ajuda", Q.code_words("        *k = ajuda();"))
        self.assertEqual(Q.code_words("     * ajuda citada num bloco"), [])
        self.assertEqual(Q.code_words("     */"), [])

    def test_a_comment_at_the_end_of_a_code_line_is_not_a_use(self):
        # `sozinha` só num comentário de fim de linha continua morta.
        other = "fn main() { let n = 0; // sozinha()\n    let m = 1; /* sozinha() */ }\n"
        dead = Q.dead_rust({"crates/x/src/a.rs": RUST_A, "crates/y/src/b.rs": other, "apps/desktop/src/c.ts": FRONT})
        self.assertEqual(dead, [("crates/x/src/a.rs", 2, "sozinha")])

    def test_a_block_comment_across_lines_is_not_a_use(self):
        # Um `/*` que só fecha linhas abaixo esconde o que está no meio, e o
        # código depois do `*/` volta a contar.
        other = "fn main() { let n = 0; /*\nsozinha()\n*/ outra(); }\n"
        dead = Q.dead_rust({"crates/x/src/a.rs": RUST_A, "crates/y/src/b.rs": other, "apps/desktop/src/c.ts": FRONT})
        self.assertEqual(dead, [("crates/x/src/a.rs", 2, "sozinha")])
        self.assertIn("outra", Q.code_words(other))

    def test_comment_marks_in_a_text_of_several_lines_are_text(self):
        # Um `/*` dentro de um texto que atravessa linhas não abre comentário.
        ts = "const m = `\n/* dentro do texto\n`;\napi.usada();\n"
        self.assertIn("usada", Q.code_words(ts, rust=False))
        rs = 'let m = "\n/* dentro do texto\n";\ndepois();\n'
        self.assertIn("depois", Q.code_words(rs))
        raw = 'let m = r#"\n/* "cru" \\\n"#;\ndepois();\n'
        self.assertIn("depois", Q.code_words(raw))
        # No TypeScript aspas simples e duplas acabam na linha.
        self.assertIn("depois", Q.code_words("const a = 'aberta\ndepois();\n", rust=False))
        # Uma palavra terminada em r antes de aspas não é texto cru.
        self.assertIn("depois", Q.code_words('let s = for"x"; depois();'))

    def test_rust_block_comments_nest(self):
        # No Rust `/* /* */ */` é um bloco só; no TypeScript o primeiro `*/` fecha.
        self.assertEqual(Q.code_words("/* a /* b */ sozinha() */ depois();"), ["depois"])
        self.assertIn("sozinha", Q.code_words("/* a /* b */ sozinha(); depois();", rust=False))

    def test_comment_marks_inside_text_are_code(self):
        # `//` e `/*` dentro de aspas não abrem comentário.
        self.assertIn("depois", Q.code_words('let u = "http://x"; depois();'))
        self.assertIn("depois", Q.code_words("let a = '\"'; depois(); // fim"))
        self.assertNotIn("fim", Q.code_words("let a = '\"'; depois(); // fim"))
        self.assertIn("depois", Q.code_words("fn f<'a>(x: &'a str) { depois() } // fim"))
        self.assertIn("depois", Q.code_words("const u = 'http://x'; depois();", rust=False))
        self.assertIn("depois", Q.code_words("const u = `a/*b`; depois();", rust=False))


API = """\
const helper = 1;
export const api = {
  usada: () => invoke("usada"),
  /** Comentário que cita `morta` não conta. */
  morta: () => invoke("morta"),
  porDentro: () => api.usada(),
  interna: () => 1,
};
export const outra = {
  fora: 1,
};
"""


class MortasApi(unittest.TestCase):
    def test_keys_are_read_only_inside_the_api_object(self):
        self.assertEqual([k for _, k in Q.api_keys(API)], ["usada", "morta", "porDentro", "interna"])

    def test_key_used_nowhere_is_dead(self):
        app = {"apps/desktop/src/A.tsx": "api.porDentro();\n// api.interna() é só comentário\n"}
        self.assertEqual(Q.dead_api_keys(API, app), [(5, "morta"), (7, "interna")])

    def test_a_key_cited_only_in_an_end_of_line_comment_is_dead(self):
        app = {"apps/desktop/src/A.tsx": "api.porDentro(); // api.interna()\nconst x = 1; /* api.interna() */\n"}
        self.assertEqual(Q.dead_api_keys(API, app), [(5, "morta"), (7, "interna")])


    def test_a_key_cited_only_in_a_block_of_lines_is_dead(self):
        app = {"apps/desktop/src/A.tsx": "api.porDentro(); /*\napi.interna()\n*/\n"}
        self.assertEqual(Q.dead_api_keys(API, app), [(5, "morta"), (7, "interna")])

    def test_a_key_used_after_a_text_of_several_lines_is_alive(self):
        app = {"apps/desktop/src/A.tsx": "api.porDentro(); api.interna();\nconst m = `\n/* texto\n`;\napi.morta();\n"}
        self.assertEqual(Q.dead_api_keys(API, app), [])

LIB = """\
fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            usada,
            // comentada,
            modulo::outra,
            esquecida,
        ])
        .run();
}
"""


class MortasComandos(unittest.TestCase):
    def test_registered_commands_are_read(self):
        self.assertEqual(Q.tauri_commands(LIB), ["usada", "outra", "esquecida"])

    def test_command_never_invoked_by_name_is_dead(self):
        front = {"apps/desktop/src/lib/api.ts": 'invoke("usada");\ninvoke(`outra`);\nconst esquecida = 1;\n'}
        self.assertEqual(Q.dead_commands(LIB, front), ["esquecida"])

    def test_a_command_named_only_in_a_block_of_lines_is_dead(self):
        front = {"apps/desktop/src/lib/api.ts": 'invoke("usada"); /*\ninvoke("esquecida")\n*/ invoke(`outra`);\n'}
        self.assertEqual(Q.dead_commands(LIB, front), ["esquecida"])

    def test_a_command_named_only_in_a_comment_is_dead(self):
        front = {"apps/desktop/src/lib/api.ts": 'invoke("usada"); // invoke("esquecida")\ninvoke(`outra`);\n'}
        self.assertEqual(Q.dead_commands(LIB, front), ["esquecida"])


class MortasLista(unittest.TestCase):
    def test_allowed_entries_need_a_reason_and_must_still_be_dead(self):
        found = [("rust:a", "x.rs:1"), ("rust:b", "x.rs:2"), ("api:c", "api.ts:3")]
        allowed = {"rust:a": "recurso a caminho", "api:c": " ", "comando:d": "sumiu"}
        self.assertEqual(Q.judge_dead(found, allowed), [
            "x.rs:2 rust:b",
            "api:c está na lista sem motivo",
            "comando:d já tem uso: tire da lista mortas_permitidas",
        ])

    def test_a_reason_must_be_written_text(self):
        # `null`, números e listas no JSON não são motivo escrito.
        found = [("rust:a", "x.rs:1"), ("rust:b", "x.rs:2"), ("rust:c", "x.rs:3")]
        allowed = {"rust:a": None, "rust:b": 0, "rust:c": ["motivo"]}
        self.assertEqual(Q.judge_dead(found, allowed), [
            "rust:a está na lista sem motivo",
            "rust:b está na lista sem motivo",
            "rust:c está na lista sem motivo",
        ])


if __name__ == "__main__":
    unittest.main()
