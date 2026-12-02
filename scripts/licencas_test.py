#!/usr/bin/env python3
"""Testes da política de licenças de scripts/licencas.py.

    python3 -m unittest scripts/licencas_test.py
"""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import licencas as L  # noqa: E402


class Politica(unittest.TestCase):
    def test_a_permissive_choice_wins_over_a_copyleft_one(self):
        self.assertEqual(L.verdict("MIT OR Apache-2.0 OR LGPL-2.1-or-later", False), ("ok", "MIT"))
        self.assertEqual(L.verdict("(MPL-2.0 OR Apache-2.0)", False), ("ok", "Apache-2.0"))
        self.assertEqual(L.verdict("MIT/Apache-2.0", False), ("ok", "MIT"))

    def test_and_needs_every_part_allowed(self):
        self.assertEqual(
            L.verdict("(MIT OR Apache-2.0) AND Unicode-3.0", False),
            ("ok", "MIT AND Unicode-3.0"),
        )
        self.assertEqual(L.verdict("MIT AND GPL-3.0-only", False)[0], "recusada")

    def test_an_exception_stays_with_its_license(self):
        self.assertEqual(
            L.verdict("Apache-2.0 WITH LLVM-exception", False),
            ("ok", "Apache-2.0 WITH LLVM-exception"),
        )

    def test_mpl_is_allowed_but_marked(self):
        self.assertEqual(L.verdict("MPL-2.0", False), ("fraca", "MPL-2.0"))

    def test_gpl_only_in_the_engine(self):
        self.assertEqual(L.verdict("GPL-3.0-only", False)[0], "recusada")
        self.assertEqual(L.verdict("GPL-3.0-only", True)[0], "ok")
        self.assertEqual(L.verdict("AGPL-3.0-only", False)[0], "recusada")

    def test_no_license_or_an_unknown_one_is_refused(self):
        self.assertEqual(L.verdict(None, True)[0], "recusada")
        self.assertEqual(L.verdict("", False)[0], "recusada")
        self.assertEqual(L.verdict("SSPL-1.0", True)[0], "recusada")
        self.assertEqual(L.verdict("Proprietary", False)[0], "recusada")

    def test_every_model_the_app_downloads_has_a_reviewed_license(self):
        repos = L.model_repos()
        self.assertIn("Qwen/Qwen3-1.7B-GGUF", repos)
        self.assertIn("ggerganov/whisper.cpp", repos)
        self.assertTrue(repos, "found the models")
        self.assertEqual(repos - L.MODELS.keys(), set())
        # The test repositories inside model.rs are not counted.
        self.assertNotIn("r", repos)


if __name__ == "__main__":
    unittest.main()
