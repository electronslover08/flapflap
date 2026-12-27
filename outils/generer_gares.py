#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
generer_gares.py - GARES_ET_PANNEAUX.md (racine du dépôt), produit depuis
app/tables/gares.json et app/tables/types_panneaux.json : une seule source.

Pour corriger une gare : modifier gares.json, puis relancer ce script.

    py outils/generer_gares.py              (écrit le fichier)
    py outils/generer_gares.py --verifier   (code 1 si le fichier n'est pas à jour)

Aucune dépendance.
"""

from __future__ import annotations

import json
import os
import sys

RACINE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TABLES = os.path.join(RACINE, "app", "tables")
SORTIE = os.path.join(RACINE, "GARES_ET_PANNEAUX.md")
FRANCAIS = os.path.join(RACINE, "app", "i18n", "fr.json")

INTRO = """\
# Gares et panneaux à palettes

Liste des gares suisses qui ont eu des panneaux de quai à palettes (« Fallblatt »), avec le type de chaque panneau. Elle sert à retrouver le tien et à choisir le bon modèle dans FlapFlap (Paramètres > Gare et tableau).

- C'est un relevé d'époque : les documents consultés vont jusqu'à 2017. Beaucoup de ces panneaux ont été remplacés depuis.
- Elle ne contient ni les textes des palettes, ni les plans, ni les adresses, ni les références du fabricant.
- Une erreur, une gare manquante ? Ouvre un ticket avec une photo de la façade.
- Ce fichier est généré par `outils/generer_gares.py` : corrige `app/tables/gares.json`, pas ce texte.

## Lire un nom de type

| Partie | Sens | Exemple : P5v(3) |
|---|---|---|
| `P` | panneau de quai | panneau de quai |
| chiffre | nombre de modules larges (catégorie, via, remarque, destination) | 5 modules larges |
| `v` | module de retard présent | avec retard |
| `e` | lettres séparées en plus des modules larges | non |
| `(n)` | nombre de lignes | 3 lignes |

Chaque panneau a en plus l'heure et les minutes. P5v(3) compte donc 5 + 2 + 1 = 8 modules. Ces règles sont déduites en comparant les panneaux. Le sens exact de `F` (PF5v) et de `A` (PA5) n'a pas été trouvé.
"""


def lire(chemin: str) -> dict:
    with open(chemin, encoding="utf-8") as f:
        return json.load(f)


def case(module: dict) -> str:
    """Signe d'un module dans le tableau des dispositions."""
    lettres = {"heure": "H", "minute": "M", "retard": "R"}
    if module["fonction"] in lettres:
        return lettres[module["fonction"]]
    return "·" if module["largeur_mm"] < 150 else "▭"


def lignes_du_type(t: dict) -> list[str]:
    """Une chaîne par ligne du panneau : « H M R ▭ » (· : une lettre)."""
    sortie = []
    for n in range(t["lignes"]):
        modules = sorted((m for m in t["modules"] if m["ligne"] == n), key=lambda m: m["x_mm"])
        cases = [case(m) for m in modules]
        nb = cases.count("·")
        if nb > 3:
            cases = [f"{nb} lettres"]
        sortie.append(" ".join(cases))
    return sortie


def section_types(types: dict, raisons: dict) -> str:
    pris = {n: t for n, t in types.items() if "raison" not in t}
    colonnes = max(t["lignes"] for t in pris.values())
    out = ["## Disposition des types pris en charge", "",
           "H = heure, M = minutes, R = retard, ▭ = module large.", "",
           "| Type | " + " | ".join(f"Ligne {n + 1}" for n in range(colonnes))
           + " | Modules | Ordre des modules |",
           "|---" * (colonnes + 3) + "|"]
    groupes: dict[tuple, list[str]] = {}
    for nom, t in pris.items():
        lignes = lignes_du_type(t)
        cle = (*lignes, *["–"] * (colonnes - len(lignes)), str(len(t["modules"])),
               "prouvé" if t["ordre_prouve"] else "supposé")
        groupes.setdefault(cle, []).append(nom)
    for cle, noms in groupes.items():
        out.append(f"| {', '.join(noms)} | " + " | ".join(cle) + " |")
    out += ["",
            "« Ordre des modules » : la place de chaque module dans le message envoyé au contrôleur. "
            "Quand il est supposé, FlapFlap demande une confirmation avant le premier envoi.", "",
            "**Le type ne suffit pas pour piloter un panneau.** Deux panneaux du même type peuvent "
            "utiliser leurs modules autrement : à Wil, le 2e module large d'un P5v(2) montre une "
            "remarque ; à Landquart, un via. Les textes imprimés changent aussi d'une gare à l'autre.", "",
            "Seul le panneau de Sierre, voie 3, a été essayé avec FlapFlap.", "",
            "## Types non pris en charge", "", "| Type | Raison |", "|---|---|"]
    out += [f"| {n} | {raisons[t['raison']]} |" for n, t in types.items() if "raison" in t]
    return "\n".join(out) + "\n"


def texte_voies(p: dict) -> str:
    voies = p["voies"]
    if voies is None:
        return f"{p['type']} : {p['lieu']}" if p.get("lieu") else p["type"]
    if len(voies) == 1:
        return f"{p['type']} : voie {voies[0]}"
    suite = [str(int(voies[0]) + n) for n in range(len(voies))] if voies[0].isdigit() else []
    if len(voies) > 6 and voies == suite:
        return f"{p['type']} : voies {voies[0]} à {voies[-1]}"
    return f"{p['type']} : voies {', '.join(voies)}"


def section_gares(gares: list[dict], types: dict) -> str:
    out = [f"## Les {len(gares)} gares", "",
           "Sans indication de voie, toute la gare a le même type. "
           "Un astérisque (*) marque un type non pris en charge par FlapFlap.", "",
           "| Gare | Type et voies | Remarque |", "|---|---|---|"]
    for g in gares:
        cases = []
        for p in g["panneaux"]:
            texte = texte_voies(p)
            if "raison" in types[p["type"]]:
                texte = texte.replace(p["type"], p["type"] + "\\*", 1)
            cases.append(texte)
        out.append(f"| {g['gare']} | {' ; '.join(cases)} | {g['remarque'] or ''} |")
    return "\n".join(out) + "\n"


def texte() -> str:
    types = lire(os.path.join(TABLES, "types_panneaux.json"))["types"]
    gares = lire(os.path.join(TABLES, "gares.json"))["gares"]
    fr = lire(FRANCAIS)
    raisons = {t["raison"]: fr["panneau.raison." + t["raison"]] for t in types.values() if "raison" in t}
    return "\n".join([INTRO, section_types(types, raisons), section_gares(gares, types)])


def main(argv: list[str]) -> int:
    nouveau = texte()
    if "--verifier" in argv:
        actuel = None
        if os.path.exists(SORTIE):
            with open(SORTIE, encoding="utf-8") as f:
                actuel = f.read()
        if actuel != nouveau:
            print(f"{SORTIE} n'est pas à jour : py outils/generer_gares.py")
            return 1
        print("GARES_ET_PANNEAUX.md est à jour.")
        return 0
    with open(SORTIE, "w", encoding="utf-8", newline="\n") as f:
        f.write(nouveau)
    print(f"Écrit : {SORTIE}")
    return 0


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    sys.exit(main(sys.argv[1:]))
