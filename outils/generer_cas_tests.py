#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
generer_cas_tests.py - Valeurs de contrôle pour les tests de l'application
Tauri (Rust et TypeScript), calculées par les fonctions Python elles-mêmes :
trames, réponses, décodeurs, alertes, bus des modules, Palinc.log, réglages,
filtre de recherche. Écrit app/donnees-test/cas_python.json (versionné).

    py outils/generer_cas_tests.py              (écrit le fichier)
    py outils/generer_cas_tests.py --verifier   (code 1 si le fichier n'est pas à jour)

Tirages au hasard : graine fixe, le fichier ne change que si le code Python change.
"""

from __future__ import annotations

import json
import os
import random
import sys
import time

RACINE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, RACINE)
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import fia_flapflap as F  # noqa: E402
import fia_gui as G  # noqa: E402
import fia_modules as M  # noqa: E402
from exporter_tables import texte_json  # noqa: E402

SORTIE = os.path.join(RACINE, "app", "donnees-test", "cas_python.json")
GRAINE = 1234
QUESTIONS_S = ["S0", "S1", "S2", "S3", "S4"]
TOUTES = ["S0", "S1", "S2", "S3", "S4", "R4", "R3", "R2", "R1"]


def hx(b: bytes) -> str:
    return b.hex()


def erreur(fonction, *args) -> str:
    try:
        fonction(*args)
    except ValueError as e:
        return str(e)
    raise AssertionError(f"{fonction.__name__}{args} aurait dû échouer")


# ------------------------------------------------------------- affichage
def cas_affichage(r: random.Random) -> list:
    neutres = [c.positions - 1 for c in F.CHAMPS]
    compositions = []
    for i, c in enumerate(F.CHAMPS):
        for p in list(range(c.positions)) + [F.POSITION_ABSENTE]:
            pos = list(neutres)
            pos[i] = p
            compositions.append((F.ADRESSE_DEFAUT, pos))
    for _ in range(200):
        pos = [r.choice(list(range(c.positions)) + [F.POSITION_ABSENTE]) for c in F.CHAMPS]
        compositions.append((r.randint(0, 255), pos))
    # départ 14:32 Lausanne (exemple du cahier des charges)
    pos = list(neutres)
    pos[0], pos[1], pos[7] = 14, F.position_minute(32), 26
    compositions.append((20, pos))
    out = []
    for adresse, pos in compositions:
        face = F.codes_face(pos)
        out.append({"adresse": adresse, "positions": pos, "codes": face,
                    "trame": hx(F.message_affichage(adresse, [face]))})
    return out


def cas_erreurs() -> dict:
    return {
        "codes_face_longueur": erreur(F.codes_face, [0] * 7),
        "code_hors_plage": erreur(F.code_palette, 40, 40),
        "code_hors_plage_62": erreur(F.code_palette, 62, 70),
        "codes_controle": erreur(F.verifier_codes, "AB\x01CD"),
        "codes_hors_table": erreur(F.verifier_codes, "AB`CD"),
        "adresse": erreur(F.verifier_adresse, 256),
        "minute": erreur(F.position_minute, 60),
    }


def cas_questions() -> list:
    out = []
    for adresse in (0, 20, 255):
        for q in ("S0", "M2S0S1", "M2S0S1S3S4R4", "M2S0S1S2S3S4R4R3R2R1", "S0R1R2", "N0"):
            out.append({"adresse": adresse, "questions": q,
                        "trame": hx(F.message_questions(adresse, q)),
                        "decoupees": F.decouper_questions(q)})
    return out


# ------------------------------------------------------------- réponses
def cas_analyser(r: random.Random) -> list:
    entrees = [
        b"\x01\x12020\x02S0@\x04", b"\x01\x12020\x02S0@\x02S1@\x02R446466666\x04\x04",
        b"\x01\x12020\x02S0@\n\x02S1@\n\x04", b"\x01\x12020\x02R2ABCDEFGH\nIJKLMNOP\x04",
        b"", b"S0@", b"\x00\xff\x01\x12020\x02S0@\x04", b"\x01\x12020\x02S0@",
        b"\x01\x02S0@\x04", b"\x01\x1202", b"\x01\x12020\x02S0\xe9\x04",
        b"\x01\x12020\x02\x02S0@\x04", b"\x01\x12020\x04", b"\x01\x01\x12020\x02S0@\x04",
        b"\x01\x12020\x02S0@\x04\x01\x12021\x02S0B\x04",
    ]
    for _ in range(40):
        entrees.append(bytes(r.choice([0x01, 0x02, 0x04, 0x12, 0x0A, 0x30, 0x40, 0x53, 0x0D,
                                       0x80, r.randint(0, 255)])
                             for _ in range(r.randint(0, 24))))
    out = []
    for e in entrees:
        adr, reps = F.analyser_reponse(e)
        out.append({"entree": hx(e), "adresse": adr, "reponses": reps})
    return out


def cas_reponse_valide(r: random.Random) -> list:
    cas = []
    for q in QUESTIONS_S:
        for c in range(0x3E, 0x62):
            cas.append((q, q + chr(c), None))
        cas += [(q, q, None), (q, q + "@@", None), (q, "S9@", None), (q, "", None), (q, "@", None)]
    lignes = ["46466666", "4646666", "46466666\n46466666", "46466666\n4646", "46466667",
              "R446466666", "\n", "", "46466666\r\n46466666\r\n", "@@@@@@@@", "BDFH0246",
              "46466666\n46466666\n46466666", "x" * 81, "0" * 80,
              # deuxième ligne : seule sa longueur compte
              "00000000\n\x01zz`~{}|", "O\"     }\n\x01\x02      "]
    for q in ("R1", "R2", "R3", "R4"):
        for rep in lignes + ["00000000", "01010101", "0000000\n00000000", "00000002",
                             "O\"      ;", "O\"     ;", "ABC`EFGH", "ABCDEFG\x7f", "R2ABCDEFGH",
                             q + "ABCDEFGH"]:
            for longueur in (None, 8, 7):
                cas.append((q, rep, longueur))
    for rep in ("N123", "N12", "X123", "N1234", ""):
        cas.append(("N0", rep, None))
    cas += [("M2", "", None), ("M2", "x", None)]
    return [{"question": q, "rep": rep, "longueur": n, "valide": F.reponse_valide(q, rep, n)}
            for q, rep, n in cas]


def cas_decodeurs() -> list:
    out = []
    for q, dec in F.DECODEURS.items():
        for c in range(0x40, 0x60):
            out.append({"question": q, "code": chr(c), "messages": dec(chr(c))})
    return out


def cas_caractere_status() -> list:
    cas = [("S0@", "S0"), ("@", "S0"), ("", "S0"), ("S0", "S0"), ("S1D", "S0"), ("S1D", "S1"),
           ("X", "S4")]
    return [{"rep": rep, "question": q, "car": F.caractere_status(rep, q)} for rep, q in cas]


def cas_lignes_readback() -> list:
    cas = [("ABCDEFGH", "R2"), ("R2ABCDEFGH", "R2"), ("R2ABCDEF", "R2"), ("A\r\nB\r\n", "R2"),
           ("", "R2"), ("\n\n", "R2"), ("ABCDEFGH\nIJKLMNOP\n", "R3"), ("R4R4464666", "R4"),
           ("R446466666", "R4"), ("R146466666\nx", "R1")]
    return [{"rep": rep, "question": q, "lignes": F.lignes_readback(rep, q)} for rep, q in cas]


def _ligne_r(r: random.Random, q: str, n: int = 8) -> str:
    if q == "R1":
        return "".join(r.choice("01") for _ in range(n))
    if q == "R4":
        return r.choice(["46466666", "46466666", "46466662", "4646666F", "0000000@"])
    return "".join(r.choice(F.CODES_62 + "@?") for _ in range(n))


def cas_formater(r: random.Random) -> list:
    base = ["S0@", "S1@", "S2@", "S3@", "S4A", "46466666", "O\"     ;", "O\"     ;", "00000000"]
    cas = [
        (TOUTES, base),
        (TOUTES, ["S0D", "S1A", "S2G", "S3T", "S4N", "46466666\n46466666", "@@@@@@@@",
                  "ABC", "00100000\n00000000"]),
        (TOUTES, ["S0B", "", "S2@", "S0@", "S4@", "4646666", "O\"     ;\nO\"     ;", "R2O\"     ;",
                  ""]),
        (TOUTES, base[:4]),
        (["S0", "R2"], ["S0P", "O?@    ;"]),
        (["N0", "X1"], ["N123", "abc"]),
        (["S0"], ["S0"]),
        (["S0"], ["@"]),
        (["R4"], ["46466666\n46466666\n"]),
        (["R4"], ["9646666X"]),
        # vrai tableau, 24.12.2026 ; puis palette 29 rendue autrement, module pas relu
        (["S0", "R1", "R2", "R3"], ["S0H", "00000000\n11111111", "U]&*:+2.\n````````",
                                    "U]&*:+2.\n        "]),
        (["R1", "R2", "R3"], ["22222222\n22222222", "!A }`   ", "!A }`   "]),
        (["R2"], ["````````\n````````"]),
    ]
    for _ in range(80):
        qs = r.sample(TOUTES, r.randint(1, len(TOUTES)))
        reps = []
        for q in qs:
            tirage = r.random()
            if tirage < 0.15:
                reps.append("")
            elif q[0] == "S":
                reps.append(q + chr(r.randint(0x40, 0x5F)))
            else:
                faces = r.choice([1, 1, 1, 2])
                reps.append("\n".join(_ligne_r(r, q) for _ in range(faces)))
        if r.random() < 0.1:
            reps = reps[:-1]
        cas.append((qs, reps))
    out = []
    for qs, reps in cas:
        out.append({"questions": qs, "reponses": reps,
                    "lignes": F.formater_reponses(qs, reps),
                    "alertes": F.alertes_etat(qs, reps)})
    return out


def cas_alertes(r: random.Random) -> list:
    out = []
    for q in QUESTIONS_S:
        for c in range(0x40, 0x60):
            rep = q + chr(c)
            out.append({"questions": [q], "reponses": [rep],
                        "alertes": F.alertes_etat([q], [rep])})
    for _ in range(60):
        reps = [q + chr(r.randint(0x40, 0x5F)) for q in QUESTIONS_S]
        out.append({"questions": QUESTIONS_S, "reponses": reps,
                    "alertes": F.alertes_etat(QUESTIONS_S, reps)})
    return out


def cas_decrire_r2() -> list:
    cas = [["O\"     ;"], ["@@@@@@@@"], ["ABC"], ["O\"     ;", "@@@@@@@@"], [""],
           ["?@`A_^]\\"], ["AAAAAAAA"]]
    return [{"lignes": l, "description": F.decrire_r2(l)} for l in cas]


def cas_lisible(r: random.Random) -> list:
    entrees = [bytes(range(0, 128)), bytes(range(128, 256)),
               F.message_affichage(20, [" " * 8]), F.message_questions(20, "S0")]
    for _ in range(20):
        entrees.append(bytes(r.randint(0, 255) for _ in range(r.randint(0, 16))))
    return [{"octets": hx(e), "lisible": F.lisible(e), "hexa": F.hexa(e)} for e in entrees]


def cas_textes() -> list:
    out = []
    for c in F.CHAMPS:
        for p in range(-1, c.positions):
            out.append({"cle": c.cle, "position": p, "texte": F.texte_position(c, p),
                        "code": F.code_palette(c.positions, p)})
    return out


def cas_minutes() -> dict:
    return {"position_minute": [F.position_minute(m) for m in range(60)],
            "minute_depuis_position": [F.minute_depuis_position(p) for p in range(62)]}


# ------------------------------------------------------------- bus des modules
def cas_bus(r: random.Random) -> dict:
    trames = []
    for cmd in (M.ALLER, M.ZERO, M.PAS, M.IMPULSION, M.CALIB_VALIDER, M.CALIB_DEBUT,
                M.CHANGER_ADRESSE, M.LIRE_POSITION, M.LIRE_ETAT, M.LIRE_VERSION, M.LIRE_TYPE,
                M.LIRE_SERIE):
        for adr in (0, 7, 255):
            trames.append({"commande": cmd, "adresse": adr, "valeur": None,
                           "trame": hx(M.trame(cmd, adr))})
            trames.append({"commande": cmd, "adresse": adr, "valeur": 14,
                           "trame": hx(M.trame(cmd, adr, 14))})
    echo = []
    envoye = M.trame(M.LIRE_POSITION, 3)
    for recu in (b"", envoye, envoye + b"\x0e", b"\x00" + envoye + b"\x0e", b"\x00\x00" + envoye,
                 envoye[:2], b"\x00" + envoye[:1], b"\x0e", b"\x00", b"\x0e\x0f", envoye[1:],
                 b"\xff\xd0\x04\x0e"):
        for e in (envoye, b""):
            echo.append({"recu": hx(recu), "envoye": hx(e), "resultat": hx(M.retirer_echo(recu, e))})
    types = [{"type": t, "texte": M.decrire_type(t)} for t in (None, 0, 1, 2, 3, 255)]
    series = []
    for s in (None, b"", b"\x01\x02\x03\x04", b"\xff\xff\xff\xff", bytes([r.randint(0, 255) for _ in range(4)])):
        series.append({"serie": None if s is None else hx(s), "format": M.format_serie(s),
                       "decimale": G.serie_decimale(s)})
    versions = [{"version": None if v is None else hx(v), "format": M.format_version(v)}
                for v in (None, b"", b"\x01\x07")]
    return {"trames": trames, "retirer_echo": echo, "types": types, "series": series,
            "versions": versions}


# ------------------------------------------------------------- Palinc.log
def cas_protocole() -> list:
    quand = time.struct_time((2026, 10, 26, 9, 5, 7, 0, 299, -1))
    cas = [
        ({"serie": "16909060", "type": "2", "adresse": "7", "pulses": "9", "i_repos": "<12",
          "i_rot": "< 170"}, "OK"),
        ({"serie": "", "type": "1", "adresse": "255", "pulses": "13", "i_repos": "8",
          "i_rot": "95"}, "Pulses hors limites"),
        ({"serie": "1234567890123", "type": "0", "adresse": "0", "pulses": "0", "i_repos": "",
          "i_rot": ""}, "Ne trouve pas position ZERO"),
        ({"serie": "1", "type": "3", "adresse": "12", "pulses": "1000", "i_repos": "12345678",
          "i_rot": "é"}, "Remarque très longue qui dépasse vingt-six caractères"),
    ]
    return [{"valeurs": v, "remarque": rem, "ligne": G.ligne_protocole(v, rem, quand)}
            for v, rem in cas]


# ------------------------------------------------------------- réglages
def cas_reglages() -> list:
    defaut = G.reglages_defaut()
    entrees = [
        {}, defaut, [], "texte", None, 3,
        {"port": "COM5", "liaison": "relecture", "adresse": 21, "delai_verif": 30,
         "maintenir": False, "theme": "dark", "journal_ouvert": True,
         "composition": {"heure": 14, "minute": 1, "retard": None, "categorie": -1,
                         "destination": 26}},
        {"port": 5, "liaison": "RS485", "adresse": 256, "delai_verif": 11, "maintenir": "oui",
         "theme": "bleu", "journal_ouvert": 1},
        {"adresse": True, "delai_verif": 61, "maintenir": 0},
        {"adresse": -1, "delai_verif": 12.0, "port": None},
        {"adresse": 1.5, "delai_verif": [13], "liaison": None},
        {"composition": []},
        {"composition": {"heure": 40, "minute": 62, "retard": -2, "categorie": "IC",
                         "via1": True, "via2": 61, "destination": 1.0, "inconnu": 3}},
        {"composition": {"heure": 39, "minute": 0}, "version": 99, "cle_inconnue": 1},
        {"theme": "system", "liaison": "envoi_seul", "adresse": 0, "delai_verif": 60},
        {"adresse": 255, "delai_verif": 12, "port": ""},
    ]
    out = []
    for e in entrees:
        reglages, erreurs = G.valider_reglages(e)
        out.append({"entree": e, "reglages": reglages, "erreurs": erreurs})
    return out


def cas_reglages_texte() -> list:
    """Texte exact du fichier partagé avec l'application Tauri (json.dump de
    ecrire_reglages) : les deux applications doivent écrire le même fichier."""
    exemple = G.reglages_defaut()
    exemple.update(port="COM5", liaison="relecture", adresse=21, delai_verif=20,
                   maintenir=False, theme="dark", journal_ouvert=True)
    exemple["composition"].update(heure=14, minute=1, categorie=F.POSITION_ABSENTE,
                                  destination=26)
    return [{"reglages": r, "texte": json.dumps(r, ensure_ascii=False, indent=2)}
            for r in (G.reglages_defaut(), exemple)]


# ------------------------------------------------------------- filtre (interface)
def cas_filtre() -> dict:
    requetes = ["", "laus", "Laus", "LAUSANNE", "lausanne ", "gen", "genève", "GENEVE", "1",
                "10", "5", "05", "0", "zu", "zürich", "#12", "#1", "@", "neutre", "absent",
                "vide", "sion", "a", "brig", "x", "secteur a", "env", "tgv", "regio", "rx",
                "direct", "il", "  sion   lausanne ", "é", "ä", "minutes plus", "train",
                "hors service", "bus", "29", "14."]
    filtres = {}
    for c in F.CHAMPS:
        entrees = G.entrees_champ(c)
        filtres[c.cle] = [{"requete": q, "positions": [e.position for e in
                                                       G.filtrer_entrees(entrees, q)]}
                          for q in requetes]
    textes = ["Zürich HB", "Genève Aéroport", "  Neuchâtel  ", "ÉCOUTEZ les", "Biel/Bienne",
              "Train à vapeur", "Straße", "œuvre", "Ça", "naïve", "Sion\tLausanne", "", "  "]
    return {"normaliser": [{"texte": t, "normalise": F._normaliser(t)} for t in textes],
            "filtres": filtres}


def cas() -> dict:
    r = random.Random(GRAINE)
    return {
        "_avertissement": "Généré par outils/generer_cas_tests.py : ne pas modifier à la main.",
        "affichage": cas_affichage(r),
        "erreurs": cas_erreurs(),
        "questions": cas_questions(),
        "analyser": cas_analyser(r),
        "reponse_valide": cas_reponse_valide(r),
        "decodeurs": cas_decodeurs(),
        "caractere_status": cas_caractere_status(),
        "lignes_readback": cas_lignes_readback(),
        "formater": cas_formater(r),
        "alertes": cas_alertes(r),
        "decrire_r2": cas_decrire_r2(),
        "lisible": cas_lisible(r),
        "textes": cas_textes(),
        "minutes": cas_minutes(),
        "bus": cas_bus(r),
        "protocole": cas_protocole(),
        "reglages": cas_reglages(),
        "reglages_texte": cas_reglages_texte(),
        "filtre": cas_filtre(),
    }


def main(argv=None) -> int:
    argv = sys.argv[1:] if argv is None else argv
    attendu = cas()
    if "--verifier" in argv:
        try:
            with open(SORTIE, encoding="utf-8") as f:
                actuel = json.load(f)
        except (OSError, ValueError) as e:
            print(f"{SORTIE} illisible ({e}) : relancer py outils/generer_cas_tests.py")
            return 1
        if actuel != json.loads(texte_json(attendu)):
            print(f"{SORTIE} n'est plus à jour : relancer py outils/generer_cas_tests.py")
            return 1
        print("Cas de test à jour.")
        return 0
    os.makedirs(os.path.dirname(SORTIE), exist_ok=True)
    with open(SORTIE, "w", encoding="utf-8", newline="\n") as f:
        f.write(texte_json(attendu))
    print(f"Écrit : {SORTIE}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
