#!/usr/bin/env python3
"""Testes do portão de scripts/conformidade.py.

    python3 -m unittest scripts/conformidade_test.py
"""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import conformidade as C  # noqa: E402

TEXT = """\
Evidência: `crates/qn-store/src/lib.rs`, `a_meeting_is_sealed_with_keys_of_its_own`
e `deny.toml`. Veja [segurança](SEGURANCA.md) e <https://www.ecfr.gov/x>.
Coluna `meetings.consent` e o comando `cargo test` não são citações.
"""


class Cited(unittest.TestCase):
    """O que conta como citação."""

    def test_tests_paths_and_links_are_told_apart(self):
        tests, paths, links = C.cited(TEXT)
        self.assertEqual(tests, {"a_meeting_is_sealed_with_keys_of_its_own"})
        self.assertEqual(paths, {"crates/qn-store/src/lib.rs", "deny.toml"})
        self.assertEqual(links, {("SEGURANCA.md", "")})

    def test_a_name_with_one_underscore_is_not_a_test(self):
        tests, _, _ = C.cited("`text_key` e `x`")
        self.assertEqual(tests, set())


class Problems(unittest.TestCase):
    """O que conta como falta."""

    def test_the_real_document_points_only_at_what_exists(self):
        doc = C.DOC.read_text(encoding="utf-8")
        self.assertEqual(C.problems(doc, C.DOC.parent, C.defined_functions()), [])

    def test_a_renamed_test_a_moved_file_and_a_dead_link_are_caught(self):
        text = "`a_test_that_is_gone_now`, `crates/nada/aqui.rs`, [x](NADA.md)"
        found = C.problems(text, C.DOC.parent, {"other_fn_name"})
        self.assertEqual(
            found,
            [
                "teste citado que não existe: a_test_that_is_gone_now",
                "arquivo citado que não existe: crates/nada/aqui.rs",
                "link que não leva a lugar nenhum: NADA.md",
            ],
        )

    def test_an_anchor_must_name_a_heading_of_its_target(self):
        own = "# Topo\n\n## O que fica fora\n\n`a_test_that_exists` [x](#o-que-fica-fora) [y](#sumiu)"
        found = C.problems(own, C.DOC.parent, {"a_test_that_exists"})
        self.assertEqual(found, ["âncora que não existe: #sumiu"])
        other = "`a_test_that_exists` [x](CONFORMIDADE.md#limites-conhecidos) [y](CONFORMIDADE.md#nada)"
        found = C.problems(other, C.DOC.parent, {"a_test_that_exists"})
        self.assertEqual(found, ["âncora que não existe: CONFORMIDADE.md#nada"])

    def test_a_bare_file_name_must_be_at_the_root_or_given_in_full(self):
        found = C.problems(
            "`a_test_that_exists` `memoria.rs` `reader.css` `deny.toml` `meetings.consent`",
            C.DOC.parent,
            {"a_test_that_exists"},
        )
        self.assertEqual(
            found,
            ["arquivo citado que não existe: memoria.rs", "arquivo citado que não existe: reader.css"],
        )

    def test_each_name_in_an_evidence_is_a_test_of_its_files(self):
        # `database` has no second `_`, and a helper is no test: both are
        # checked against the file the evidence names.
        ok = "- `crates/qn-sync-server/tests/server.rs`, `deleting_leaves_only_a_closed_id_in_memory` e `database`.\n"
        self.assertEqual(C.evidence_problems(ok), [])
        gone = (
            "**Evidência.** `crates/qn-sync-server/tests/server.rs`: `databases`,\n"
            "`deleting_leaves_only_a_closed_id_on`.\n\n"
            "- `scripts/qualidade.py` (`gate`, `fuzz`) não cita arquivo Rust.\n"
        )
        where = "crates/qn-sync-server/tests/server.rs"
        self.assertEqual(
            C.evidence_problems(gone),
            [
                f"teste citado que não está em {where}: databases",
                f"teste citado que não está em {where}: deleting_leaves_only_a_closed_id_on",
            ],
        )

    def test_a_document_that_cites_no_test_is_an_error(self):
        self.assertEqual(
            C.problems("nada aqui", C.DOC.parent, set()),
            ["o documento não cita nenhum teste"],
        )


class Slugs(unittest.TestCase):
    """As âncoras como o GitHub as dá."""

    def test_accents_stay_punctuation_goes_and_repeats_are_numbered(self):
        self.assertEqual(
            C.slugs("## O que fica fora do código\n## 1. Cifra em repouso\n## Notas\n## Notas"),
            {"o-que-fica-fora-do-código", "1-cifra-em-repouso", "notas", "notas-1"},
        )


class Declared(unittest.TestCase):
    """Só uma declaração de verdade conta como teste que existe."""

    def test_commented_and_quoted_functions_do_not_count(self):
        source = """
fn real_one() {}
// fn commented_out_test() {}
/* fn in_a_block() { /* nested */ fn still_inside() {} } */
fn after_the_block(x: &'static str) -> char { let _ = "fn in_a_string() {}"; let _ = r#"fn in_raw()"#; '"' }
const BYTES: &[u8] = br#"um " fn in_raw_bytes() {} " dois"#;
fn last_one<'a>(_: &'a str) {}
"""
        self.assertEqual(
            set(C.FN.findall(C.code_only(source))),
            {"real_one", "after_the_block", "last_one"},
        )

    def test_only_functions_marked_as_tests_count_as_tests(self):
        source = """
#[test]
fn plain() {}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "slow"]
async fn awaited() {}
fn helper() {}
// #[test]
// fn commented() {}
"""
        self.assertEqual(set(C.TEST_FN.findall(C.code_only(source))), {"plain", "awaited"})


if __name__ == "__main__":
    unittest.main()
