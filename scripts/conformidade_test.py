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
        self.assertEqual(links, {"SEGURANCA.md"})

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

    def test_a_document_that_cites_no_test_is_an_error(self):
        self.assertEqual(
            C.problems("nada aqui", C.DOC.parent, set()),
            ["o documento não cita nenhum teste"],
        )


if __name__ == "__main__":
    unittest.main()
