#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
exporter_tables.py - Tables de l'application Tauri (app/tables/flapflap.json),
produites depuis fia_flapflap.py, fia_modules.py et fia_gui.py : une seule
source, aucune table recopiée à la main.

Le JSON est versionné : le build de l'application ne demande pas Python.
Après toute modification d'une table Python, relancer ce script.

    py outils/exporter_tables.py              (écrit le fichier)
    py outils/exporter_tables.py --verifier   (code 1 si le fichier n'est pas à jour)

Dépendances : celles de fia_gui.py (customtkinter ; aucune fenêtre n'est créée).
"""

from __future__ import annotations

import json
import os
import sys

RACINE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, RACINE)

import fia_flapflap as F  # noqa: E402
import fia_gui as G  # noqa: E402
import fia_modules as M  # noqa: E402

SORTIE = os.path.join(RACINE, "app", "tables", "flapflap.json")
AVERTISSEMENT = ("Généré par outils/exporter_tables.py depuis fia_flapflap.py, "
                 "fia_modules.py et fia_gui.py : ne pas modifier à la main.")


def _palette(cle: str, pos: int) -> dict:
    """Rendu d'une position : résultat de style_palette et texte_palette."""
    st = G.style_palette(cle, pos)
    return {"position": pos, "texte": G.texte_palette(cle, pos), "fond": st["fond"],
            "couleur_texte": st["texte"], "italique": st["italique"], "oeil": st["oeil"],
            "zone_gauche": st["zone_gauche"], "cartouche": st["cartouche"]}


def tables() -> dict:
    return {
        "_avertissement": AVERTISSEMENT,
        "controle": {"SOH": F.SOH, "STX": F.STX, "EOT": F.EOT, "NL": F.NL, "HOME": F.HOME,
                     "ERP": F.ERP, "DC2": F.DC2, "DC3": F.DC3,
                     "code_min": F.CODE_MIN, "code_max": F.CODE_MAX},
        "codes": {"40": F.CODES_40, "62": F.CODES_62},
        "codes_40_relus": F.CODES_40_RELUS,
        "non_relu": F.NON_RELU,
        "neutre": F.NEUTRE,
        "absent": F.ABSENT,
        "position_absente": F.POSITION_ABSENTE,
        "oeil": F.OEIL,
        "champs": [{"cle": c.cle, "libelle": c.libelle, "positions": c.positions,
                    "textes": {str(p): t for p, t in sorted(c.textes.items())}}
                   for c in F.CHAMPS],
        "obsoletes": {c.cle: list(F.OBSOLETES.get(c.cle, ())) for c in F.CHAMPS},
        "r4_signif": F.R4_SIGNIF,
        "config_r4_attendue": F.CONFIG_R4_ATTENDUE,
        "palettes": {c.cle: [_palette(c.cle, p) for p in range(c.positions)]
                     for c in F.CHAMPS},
        "entrees": {c.cle: [{"position": e.position, "legende": e.legende,
                             "recherche": e.recherche} for e in G.entrees_champ(c)]
                    for c in F.CHAMPS},
        "couleurs": {"bleu_cff": G.BLEU_CFF, "rouge_cff": G.ROUGE_CFF, "jaune": G.JAUNE,
                     "blanc": G.BLANC, "noir": G.NOIR, "cadre": G.CADRE,
                     "vide_palette": G.VIDE_PALETTE, "jaune_etiquette": G.JAUNE_ETIQUETTE},
        "disposition": {
            "modules": {cle: list(v) for cle, v in G.DISPOSITION.items()},
            "cache_ligne1": list(G.CACHE_LIGNE1),
            "largeur_738": G.LARGEUR_738, "x_droite": G.X_DROITE,
            "zone_gauche_mm": G.ZONE_GAUCHE_MM, "numero_voie": G.NUMERO_VOIE,
            "mot_voie": G.MOT_VOIE, "plaque_mm": G.PLAQUE_MM, "haut_module_mm": G.HAUT_MODULE_MM,
            "ecart_mm": G.ECART_MM,
            "haut_palette_bouton": G.HAUT_PALETTE_BOUTON,
            "haut_palette_liste": G.HAUT_PALETTE_LISTE,
            "haut_ligne_liste": G.HAUT_LIGNE_LISTE,
            "lignes_liste_max": G.LIGNES_LISTE_MAX,
        },
        "bus": {"debut": M.DEBUT, "aller": M.ALLER, "zero": M.ZERO, "pas": M.PAS,
                "impulsion": M.IMPULSION, "calib_valider": M.CALIB_VALIDER,
                "calib_debut": M.CALIB_DEBUT, "changer_adresse": M.CHANGER_ADRESSE,
                "lire_position": M.LIRE_POSITION, "lire_etat": M.LIRE_ETAT,
                "lire_version": M.LIRE_VERSION, "lire_type": M.LIRE_TYPE,
                "lire_serie": M.LIRE_SERIE, "adresse_neuve": M.ADRESSE_NEUVE,
                "longueur_reponse": {str(k): v for k, v in M.LONGUEUR_REPONSE.items()},
                "types": {str(k): v for k, v in M.TYPES.items()}},
        "palinc": {
            "nb_positions": list(G.NB_POSITIONS),
            "type_par_positions": G.TYPE_PAR_POSITIONS,
            "limites_pulses": {k: list(v) for k, v in G.LIMITES_PULSES.items()},
            "courant_repos": G.COURANT_REPOS,
            "courant_rotation": {"petit": G.COURANT_ROTATION[False],
                                 "grand": G.COURANT_ROTATION[True]},
            "champs_protocole": [list(c) for c in G.CHAMPS_PROTOCOLE],
            "remarques_protocole": G.REMARQUES_PROTOCOLE,
            "entete_protocole": G.ENTETE_PROTOCOLE,
            "grands_sierre": sorted(G.GRANDS_SIERRE),
        },
        "constantes": {
            "adresse_defaut": F.ADRESSE_DEFAUT,
            "intervalle_renvoi_s": F.INTERVALLE_RENVOI_S,
            "intervalle_maintien_s": G.INTERVALLE_MAINTIEN_MS // 1000,
            "delai_apres_break_s": F.DELAI_APRES_BREAK_S,
            "essais_question": F.ESSAIS_QUESTION,
            "pause_commandes_s": F.PAUSE_COMMANDES_S,
            "fifo_emission": F.FIFO_EMISSION,
            "delai_verif_s": G.DELAI_VERIF_S,
            "delai_verif_min_s": G.DELAI_VERIF_MIN_S,
            "delai_verif_max_s": G.DELAI_VERIF_MAX_S,
            "delai_sauvegarde_ms": G.DELAI_SAUVEGARDE_MS,
            "version_reglages": G.VERSION_REGLAGES,
        },
        "textes": {
            "cibles": {"tableau": G.CIBLE_TABLEAU, "modules": G.CIBLE_MODULES},
            "profils": {"tableau": list(G.PROFILS[G.CIBLE_TABLEAU]),
                        "modules": list(G.PROFILS[G.CIBLE_MODULES])},
            "vues": G.VUES,
            "liaisons": G.LIAISONS,
            "themes": G.THEMES,
            "aide": {cle: {"titre": t, "texte": x} for cle, (t, x) in G.AIDE.items()},
            "rappel_interrupteur": G.RAPPEL_INTERRUPTEUR,
            "rappel_modules": G.RAPPEL_MODULES,
        },
    }


def _json(v, retrait: str = "") -> str:
    """Objets indentés, listes d'objets à raison d'un élément par ligne, le
    reste compact : fichier court et diffs lisibles."""
    if isinstance(v, dict) and v and any(isinstance(x, (dict, list)) for x in v.values()):
        dedans = retrait + " "
        lignes = [f"{dedans}{json.dumps(k, ensure_ascii=False)}: {_json(x, dedans)}"
                  for k, x in v.items()]
        return "{\n" + ",\n".join(lignes) + "\n" + retrait + "}"
    if isinstance(v, list) and v and all(isinstance(x, dict) for x in v):
        dedans = retrait + " "
        lignes = [dedans + json.dumps(x, ensure_ascii=False) for x in v]
        return "[\n" + ",\n".join(lignes) + "\n" + retrait + "]"
    return json.dumps(v, ensure_ascii=False)


def texte_json(t: dict) -> str:
    return _json(t) + "\n"


def main(argv=None) -> int:
    argv = sys.argv[1:] if argv is None else argv
    attendu = tables()
    if "--verifier" in argv:
        try:
            with open(SORTIE, encoding="utf-8") as f:
                actuel = json.load(f)
        except (OSError, ValueError) as e:
            print(f"{SORTIE} illisible ({e}) : relancer py outils/exporter_tables.py")
            return 1
        # comparaison du contenu (pas des octets : indépendante des fins de ligne)
        if actuel != json.loads(texte_json(attendu)):
            print(f"{SORTIE} n'est plus à jour : relancer py outils/exporter_tables.py")
            return 1
        print("Tables à jour.")
        return 0
    os.makedirs(os.path.dirname(SORTIE), exist_ok=True)
    with open(SORTIE, "w", encoding="utf-8", newline="\n") as f:
        f.write(texte_json(attendu))
    print(f"Écrit : {SORTIE}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
