#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Les fichiers JSON de l'application Tauri (app/) sont produits par les
scripts d'outils/ depuis les fichiers Python : ils doivent être à jour.
Sinon : py outils/exporter_tables.py (et py outils/generer_cas_tests.py)."""

import io
import os
import sys
import unittest
from contextlib import redirect_stdout

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "outils"))

import exporter_tables  # noqa: E402
import generer_cas_tests  # noqa: E402


class TestTablesApp(unittest.TestCase):
    def verifier(self, module):
        with redirect_stdout(io.StringIO()) as sortie:
            code = module.main(["--verifier"])
        self.assertEqual(code, 0, sortie.getvalue())

    def test_tables_a_jour(self):
        self.verifier(exporter_tables)

    def test_cas_de_test_a_jour(self):
        self.verifier(generer_cas_tests)


if __name__ == "__main__":
    unittest.main()
