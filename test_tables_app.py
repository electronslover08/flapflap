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
import fia_flapflap as F  # noqa: E402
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

    def test_palettes_obsoletes(self):
        """Obsolète : une palette imprimée du module, jamais le neutre."""
        self.assertLessEqual(set(F.OBSOLETES), set(F.CHAMPS_PAR_CLE))
        for cle, positions in F.OBSOLETES.items():
            champ = F.CHAMPS_PAR_CLE[cle]
            self.assertEqual(list(positions), sorted(set(positions)), cle)
            for p in positions:
                self.assertIn(p, champ.textes, f"{cle} {p}")
                self.assertLess(p, champ.positions - 1, f"{cle} {p}")
        self.assertEqual({c: len(p) for c, p in F.OBSOLETES.items()},
                         {"categorie": 33, "via1": 13, "remarque": 25, "via2": 3, "destination": 14})
        # les deux palettes de BINI restent valables
        self.assertNotIn(3, F.OBSOLETES["via2"])
        self.assertNotIn(1, F.OBSOLETES["destination"])


if __name__ == "__main__":
    unittest.main()
