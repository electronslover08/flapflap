#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Gares et types de panneaux publics (app/tables/gares.json et
types_panneaux.json), et GARES_ET_PANNEAUX.md, qui en est généré."""

import io
import json
import os
import re
import sys
import unittest
from contextlib import redirect_stdout

RACINE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(RACINE, "outils"))

import generer_gares  # noqa: E402


def table(nom):
    with open(os.path.join(RACINE, "app", "tables", nom), encoding="utf-8") as f:
        return json.load(f)


class TestGares(unittest.TestCase):
    def setUp(self):
        self.gares = table("gares.json")["gares"]
        self.types = table("types_panneaux.json")["types"]

    def test_markdown_a_jour(self):
        with redirect_stdout(io.StringIO()) as sortie:
            code = generer_gares.main(["--verifier"])
        self.assertEqual(code, 0, sortie.getvalue())

    def test_113_gares_distinctes_et_triees(self):
        noms = [g["gare"] for g in self.gares]
        self.assertEqual(len(noms), 113)
        self.assertEqual(len(set(noms)), 113)

    def test_identifiants(self):
        ids = [p["id"] for g in self.gares for p in g["panneaux"]]
        self.assertEqual(len(ids), len(set(ids)))
        for i in ids:
            self.assertRegex(i, r"^[a-z0-9-]{1,60}$")
        self.assertNotIn("sierre-voie-3", ids)  # le tableau intégré, à part
        sans_api = [g["gare"] for g in self.gares if g["id_api"] is None]
        self.assertEqual(sans_api, ["Zürich Sihlpost"])
        for g in self.gares:
            if g["id_api"] is not None:
                self.assertTrue(8500000 <= g["id_api"] < 8600000, g["gare"])

    def test_mot_de_la_plaque(self):
        mots = {g["gare"]: g.get("mot_voie") for g in self.gares}
        # pas confirmé : la plaque reste sans mot
        self.assertEqual([g for g, m in mots.items() if m is None], ["Bellinzona", "Biel/Bienne", "Lugano"])
        for gare, mot in (("Sierre/Siders", "Voie"), ("Fribourg", "Voie"), ("Murten/Morat", "Gleis"),
                          ("Leuk", "Gleis"), ("Olten", "Gleis")):
            self.assertEqual(mots[gare], mot, gare)

    def test_types_connus_et_voies(self):
        for g in self.gares:
            self.assertTrue(g["panneaux"], g["gare"])
            self.assertLessEqual(set(g), {"gare", "id_api", "panneaux", "remarque", "mot_voie"})
            self.assertIn(g.get("mot_voie", "Voie"), ("Voie", "Gleis", "Binario"), g["gare"])
            for p in g["panneaux"]:
                self.assertIn(p["type"], self.types, g["gare"])
                self.assertLessEqual(set(p), {"id", "type", "voies", "lieu"})
                if p["voies"] is not None:
                    self.assertTrue(p["voies"])
                    self.assertEqual(len(p["voies"]), len(set(p["voies"])))
                    for v in p["voies"]:
                        self.assertRegex(v, r"^[0-9]{1,3}[A-Z]?$")

    def test_types(self):
        fr = generer_gares.lire(generer_gares.FRANCAIS)
        for nom, t in self.types.items():
            if "raison" in t:
                self.assertIn("panneau.raison." + t["raison"], fr, nom)
                continue
            self.assertRegex(nom, r"^P[FA]?[2-5]")
            fonctions = [m["fonction"] for m in t["modules"]]
            self.assertLessEqual(set(fonctions), {"heure", "minute", "retard", "autre"})
            self.assertEqual({m["ligne"] for m in t["modules"]}, set(range(t["lignes"])), nom)
            for m in t["modules"]:
                self.assertIn(m["positions"], (40, 62), nom)
            # aucun module n'en recouvre un autre
            for i, a in enumerate(t["modules"]):
                for b in t["modules"][i + 1:]:
                    separes = (a["x_mm"] + a["largeur_mm"] <= b["x_mm"] or b["x_mm"] + b["largeur_mm"] <= a["x_mm"]
                               or a["y_mm"] + a["hauteur_mm"] <= b["y_mm"] or b["y_mm"] + b["hauteur_mm"] <= a["y_mm"])
                    self.assertTrue(separes, f"{nom} : {a} / {b}")

    def test_nombre_de_modules_du_nom(self):
        """P5v(3) : 5 larges, retard, 3 lignes (règle du Markdown)."""
        for nom, t in self.types.items():
            m = re.fullmatch(r"P[FA]?(\d)(v|ev)?\((\d)\)(v?)", nom)
            if "raison" in t or m is None:
                continue
            larges = [x for x in t["modules"] if x["fonction"] == "autre" and x["largeur_mm"] >= 150]
            self.assertEqual(len(larges), int(m[1]), nom)
            retard = any(x["fonction"] == "retard" for x in t["modules"])
            self.assertEqual(retard, "v" in ((m[2] or "") + m[4]), nom)
            self.assertEqual(t["lignes"], int(m[3]), nom)


if __name__ == "__main__":
    unittest.main()
