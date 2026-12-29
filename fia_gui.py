#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
fia_gui.py - Interface graphique (CustomTkinter) pour le tableau de quai CFF
à palettes (P5v(3), Sierre).

Deux cibles :
  - « Tableau » : le contrôleur COTAP-I affiche un départ complet
    (protocole hôte, 9600 bauds 7E1, fia_flapflap.py) ;
  - « Modules » : programmation directe des modules à palettes sur leur bus
    (19200 bauds 8N2, fia_modules.py), comme Palinc_Test sans COTAPI.

L'aperçu reproduit la disposition de la liste de sérigraphie 5494 Sierre SER
2017 (page 2) et le rendu des catégories (page 3 : couleurs, logos, œil).

Lancement (Windows) :  double-clic sur lancer_interface.bat, ou  py fia_gui.py
Dépendances         :  py -m pip install -r requirements.txt
                       (pyserial, customtkinter)
"""

from __future__ import annotations

import json
import math
import os
import queue
import sys
import tempfile
import threading
import time
import tkinter as tk
import tkinter.font as tkfont
from tkinter import messagebox, ttk
from typing import Callable, Dict, List, NamedTuple, Optional, Tuple

try:
    import customtkinter as ctk
except ImportError:  # message lisible au lieu d'une trace Python
    racine = tk.Tk()
    racine.withdraw()
    messagebox.showerror("Module manquant",
                         "CustomTkinter n'est pas installé.\n\nDans une invite de commande, "
                         "dans le dossier du programme :\n\n"
                         "    py -m pip install -r requirements.txt")
    sys.exit(1)

import fia_flapflap as F
import fia_modules as M

# ------------------------------------------------------------------ couleurs
BLEU_CFF = "#2d327d"        # matière des palettes (« Bleu CFF »)
ROUGE_CFF = "#eb0000"       # remarque 2) fond rouge
JAUNE = "#ffd200"           # remarque 5) texte jaune
BLANC = "#ffffff"
NOIR = "#000000"
CADRE = "#1b1d22"           # boîtier du tableau
VIDE_PALETTE = "#4a5096"
# couleurs d'état (clair, sombre) : lisibles sur les deux thèmes
ROUGE = ("#c62828", "#ef5350")
VERT = ("#2e7d32", "#66bb6a")
ORANGE = ("#a35200", "#ffb74d")

# ------------------------------------------------------------------ apparence
# Une seule couleur d'accent : le bleu CFF, plus clair en thème sombre (sinon
# il se distingue mal du fond). Le rouge reste réservé aux erreurs.
ACCENT = ("#2d327d", "#5a62c8")
ACCENT_SURVOL = ("#22265f", "#4b52b0")
FOND_FENETRE = ("gray94", "gray11")
FOND_CARTE = ("gray99", "gray16")
FOND_CHAMP = ("gray90", "gray22")
FOND_DESACTIVE = ("gray84", "gray26")     # bouton plein désactivé
BORD = ("gray80", "gray26")
SURVOL = ("gray88", "gray22")
TEXTE = ("gray10", "gray90")
TEXTE_DISCRET = ("gray40", "gray62")
ESP = 8                                   # grille d'espacement (px) : 4, 8, 16, 24
LARGEUR_PANNEAU = 340                     # panneau « Paramètres »
HAUT_PALETTE_BOUTON = 30                  # palette dessinée dans le bouton d'un champ
HAUT_PALETTE_LISTE = 40                   # palette dessinée dans la liste déroulante
HAUT_LIGNE_LISTE = 48
LIGNES_LISTE_MAX = 9                      # lignes visibles de la liste déroulante
ENTETE_LISTE = 30 + 3 * ESP               # champ de recherche et marges
STYLE_SECONDAIRE = dict(fg_color="transparent", border_width=1, border_color=BORD,
                        text_color=TEXTE, hover_color=SURVOL)
STYLE_DISCRET = dict(fg_color="transparent", border_width=0, text_color=TEXTE,
                     hover_color=SURVOL)
STYLE_MENU = dict(fg_color=FOND_CHAMP, button_color=FOND_CHAMP, button_hover_color=SURVOL,
                  text_color=TEXTE)
COULEURS_JOURNAL = {   # étiquette : (clair, sombre)
    "erreur": ("#c62828", "#ef5350"), "alerte": ("#a35200", "#ffb74d"),
    "ok": ("#2e7d32", "#66bb6a"), "octets": ("#777777", "#9a9a9a"),
}

INTERVALLE_MAINTIEN_MS = 60_000                       # S0 chaque minute (relecture)
INTERVALLE_RENVOI_MS = F.INTERVALLE_RENVOI_S * 1000   # renvoi (envoi seul)
DELAI_VERIF_S = 13                                    # un balayage dure ~12 s
DELAI_VERIF_MIN_S, DELAI_VERIF_MAX_S = 12, 60         # délai réglable (Paramètres)

CIBLE_TABLEAU = "Tableau (contrôleur COTAP-I)"
CIBLE_MODULES = "Modules (programmation, bus direct)"
PROFILS = {CIBLE_TABLEAU: ("9600", "7E1"), CIBLE_MODULES: ("19200", "8N2")}

# Vues (une seule visible, choisie par le menu « Vue ») et cible de chacune
VUE_AFFICHAGE, VUE_MODULES = "affichage", "modules"
VUES = {VUE_AFFICHAGE: "Affichage", VUE_MODULES: "Programmation des modules"}
CIBLE_PAR_VUE = {VUE_AFFICHAGE: CIBLE_TABLEAU, VUE_MODULES: CIBLE_MODULES}

# Affichage : RS232 sur le connecteur DB25 « PC RS232 » du COTAP-I (adaptateur
# USB-série). « RS232 : envoi seul » + RTS fixe = réglage qui fonctionne
# (essais 25.10.2026)
LIAISON_ENVOI = "RS232 : envoi seul"
LIAISON_BIDIR = "RS232 : avec relecture"

THEMES = {"Système": "system", "Clair": "light", "Sombre": "dark"}

RAPPEL_INTERRUPTEUR = ("Interrupteur de la carte contrôleur : vers le BAS (« Betrieb »). "
                       "Vers le haut = mode TEST : le contrôleur ignore le texte du PC. "
                       "Chaque message commence par ERP (effacer l'image, curseur au début) : "
                       "plus besoin d'éteindre le tableau entre deux affichages.")
RAPPEL_MODULES = ("Cette vue parle directement aux modules : il faut un adaptateur USB-RS485 "
                  "sur le bus des modules (bornier B8 « Schaltwerk-Daten », A/B), carte "
                  "contrôleur RETIRÉE, 30 V en service. Sans toucher au câblage, essayer "
                  "plutôt Palinc_Test avec l'adresse COTAPI 020. "
                  "Un module neuf a l'adresse 255.")
AIDE = {   # aide « ? » de la barre d'état, selon la vue
    VUE_AFFICHAGE: ("Aide : affichage", "\n\n".join([
        "Liaison : adaptateur USB-série, RS232 sur le connecteur DB25 « PC RS232 » du "
        "COTAP-I, 9600 bauds 7E1, RTS levé en permanence, adresse 020.",
        RAPPEL_INTERRUPTEUR,
        "Sans dialogue pendant 8 min, le tableau se met au neutre : « Maintenir "
        "l'affichage » (Paramètres) renvoie l'affichage toutes les 3 min.",
        "« RS232 : avec relecture » interroge le tableau (une question par message) ; "
        "la vérification relit R1 après un balayage complet (~12 s)."])),
    VUE_MODULES: ("Aide : programmation des modules", "\n\n".join([
        RAPPEL_MODULES,
        "Réglages du bus : 19200 bauds 8N2, choisis automatiquement en ouvrant cette vue. "
        "Procédure détaillée : MODE_EMPLOI.pdf."])),
}

# ---------------------------------- assistant Palinc_Test (vue des modules)
# Fenêtres et textes français de Palinc_Test (doc. 3380.525.03, palinc_dico.txt)
BARRE_PALINC = ACCENT                     # barre de titre des fenêtres Palinc
JAUNE_ETIQUETTE = "#ffff00"
TEXTE_NORMAL = ("#1a1a1a", "#e6e6e6")
NB_POSITIONS = ("40", "62", "80", "2")
# Type renvoyé par le module (lecture DD) : 40 -> 1 et 62 -> 2 comme
# fia_modules.TYPES ; 2 -> 0 lu sur une capture de Palinc ; 80 -> 3 SUPPOSÉ.
TYPE_PAR_POSITIONS = {"40": 1, "62": 2, "80": 3, "2": 0}
POSITIONS_PAR_TYPE = {t: nb for nb, t in TYPE_PAR_POSITIONS.items()}
LIMITES_PULSES = {"40": (8, 12), "62": (7, 11), "80": (6, 10)}   # « Limites: 8 à 12 »...
COURANT_REPOS = "<12"                                          # mA, valeur de Palinc
COURANT_ROTATION = {False: "< 110", True: "< 170"}            # mA, selon « > 180 mm »
CHAMPS_PROTOCOLE = [("serie", "Numéro de série"), ("type", "Type"), ("adresse", "Adresse"),
                    ("pulses", "Pulses"), ("i_repos", "Courant au repos"),
                    ("i_rot", "Courant en mouvement")]
REMARQUES_PROTOCOLE = ["OK", "Courant au repos trop grand", "Courant au repos trop petit",
                       "Courant en mouvement trop grand", "Courant en mouvement trop petit",
                       "Ne répond pas", "Ne tourne pas", "Pulses hors limites",
                       "Ne trouve pas position ZERO"]
FICHIER_PROTOCOLE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "Palinc.log")
ENTETE_PROTOCOLE = ("Date     ,Time    ,   SN    , TY, ADR,PSL,  I1  ,  I2  ,"
                    "  Rem                     ")
# modules de plus de 180 mm sur le tableau de Sierre (heure et minute : 150 mm)
GRANDS_SIERRE = {"retard", "categorie", "via1", "remarque", "via2", "destination"}

# ------------------------------------------------- disposition (page 2 SER)
# Positions en mm dans la zone des modules (largeurs réelles GEI 150 / 350 /
# 738). La colonne de droite (catégorie, remarque, destination) est alignée ;
# sur la ligne 1, heure + minute + cache + retard occupent la largeur d'un via.
LARGEUR_738 = 738
X_DROITE = LARGEUR_738 + 6
DISPOSITION: Dict[str, Tuple[int, int, int]] = {   # clé : (ligne, x, largeur)
    "heure": (0, 0, 150),
    "minute": (0, 153, 150),
    "retard": (0, X_DROITE - 6 - 350, 350),
    "categorie": (0, X_DROITE, LARGEUR_738),
    "via1": (1, 0, LARGEUR_738),
    "remarque": (1, X_DROITE, LARGEUR_738),
    "via2": (2, 0, LARGEUR_738),
    "destination": (2, X_DROITE, LARGEUR_738),
}
CACHE_LIGNE1 = (306, X_DROITE - 6 - 350 - 3)      # bande fixe entre minute et retard
ZONE_GAUCHE_MM = 420                              # zone de la plaque « voie »
NUMERO_VOIE = "3"                                 # tableau de Sierre : voie 3 (fixe)
MOT_VOIE = "Voie"                                 # écrit sur la plaque de Sierre
# Plaque du numéro de voie : cadre de 226 x 226 mm mesuré à Sierre, le reste
# d'après une photo redressée à cette échelle (± 3 mm). Depuis le coin haut
# gauche du cadre ; « corps » : hauteur de la police (Helvetica gras) en mm.
PLAQUE_MM = {
    "cote": 226, "trait": 3.2, "rayon": 14,
    "sous_module": 19,                            # cadre sous le haut de la 1re rangée
    "mot_corps": 28.5, "mot_x": 33, "mot_base": 48.5,
    "numero_corps": 180, "numero_base": 195.5,
    "numero_large": 180,                          # un numéro plus long est réduit
}
HAUT_MODULE_MM = 140                              # modules GEI : 140 mm de haut
ECART_MM = 10

# ------------------------------------------- rendu des catégories (page 3)
# Colonne « Rem » de la feuille 5494-500D :
#   1) fond bleu / texte blanc   2) fond rouge / texte blanc
#   3) zone gauche : fond blanc / texte noir   5) fond bleu / texte jaune
REM_COULEURS = {1: (BLEU_CFF, BLANC), 2: (ROUGE_CFF, BLANC), 3: (BLEU_CFF, BLANC),
                5: (BLEU_CFF, JAUNE)}
REM_CATEGORIE = {
    1: 5, 2: 2, 3: 2, 4: 2, 5: 2, 6: 2, 7: 2, 8: 2, 9: 2, 10: 2, 11: 2, 12: 2,
    13: 2, 14: 2, 15: 2, 16: 1, 17: 2, 18: 2, 19: 2, 20: 5, 21: 5, 22: 5, 23: 5,
    24: 5, 25: 2, 26: 2, 27: 2, 29: 3, 31: 2, 33: 2, 36: 2, 37: 2, 38: 2, 39: 2,
    40: 2, 41: 2, 42: 2, 43: 2, 44: 2, 45: 5, 46: 5, 47: 5, 48: 5, 49: 5, 51: 2,
    53: 2,
}
LOGOS_CATEGORIE = {3, 4, 5, 6, 13, 14, 15, 19, 25, 31, 33}   # écrits en gras italique
OEIL_CATEGORIE = {14, 16, 18, 44}                           # pictogramme œil à droite


def style_palette(cle: str, pos: Optional[int]) -> dict:
    """Couleurs et décor d'une palette pour l'aperçu."""
    style = {"fond": BLEU_CFF, "texte": BLANC, "italique": False, "oeil": False,
             "zone_gauche": None, "cartouche": None}
    if cle != "categorie" or pos is None:
        return style
    rem = REM_CATEGORIE.get(pos)
    if rem:
        style["fond"], style["texte"] = REM_COULEURS[rem]
    style["italique"] = pos in LOGOS_CATEGORIE
    style["oeil"] = pos in OEIL_CATEGORIE
    if pos == 29:                      # « R » sur zone blanche, puis « Regio »
        style["zone_gauche"] = "R"
    if pos == 31:                      # TGV + cartouche « Lyria »
        style["cartouche"] = "Lyria"
    return style


def texte_palette(cle: str, pos: Optional[int]) -> str:
    """Texte à écrire sur la palette (sans l'emoji œil, dessiné à part)."""
    if pos is None:
        return ""
    champ = F.CHAMPS_PAR_CLE[cle]
    t = F.texte_position(champ, pos)
    if t in ("(neutre)", "(palette vide)", "(module absent)"):
        return ""
    t = t.replace(F.OEIL, "").strip()
    if cle == "categorie" and pos == 29:
        return "Regio"
    if cle == "categorie" and pos == 31:
        return "TGV"
    return t


class Entree(NamedTuple):
    """Une ligne de la liste déroulante d'un champ."""
    position: int        # position de la palette (neutre = dernière, @ = POSITION_ABSENTE)
    legende: str         # à droite de la palette : « #22 », « neutre », « @ »
    recherche: str       # texte normalisé pour le filtre (sans accents ni majuscules)


def entrees_champ(champ: F.Champ) -> List[Entree]:
    """Neutre, module absent (@), puis les palettes qui portent un texte
    (ordre des positions ; minutes dans l'ordre 00-59)."""
    neutre = champ.positions - 1
    entrees = [Entree(neutre, "neutre", "neutre vide"),
               Entree(F.POSITION_ABSENTE, "@", F._normaliser("module absent hors service @"))]
    positions = sorted(champ.textes)
    if champ.cle == "minute":
        positions.sort(key=lambda p: int(champ.textes[p]))
    for p in positions:
        t = champ.textes[p]
        mots = [t, f"#{p}"]
        if champ.cle in ("heure", "minute"):          # « 5 » trouve « 05 »
            mots.append(str(int(t.rstrip("."))))
        entrees.append(Entree(p, f"#{p}", F._normaliser(" ".join(mots))))
    return entrees


def filtrer_entrees(entrees: List[Entree], requete: str) -> List[Entree]:
    """Filtre sans accents ni majuscules (« laus » -> Lausanne). Ordre : mot
    identique, puis début de mot, puis le reste (« 1 » donne 1 avant 10)."""
    q = F._normaliser(requete)
    if not q:
        return list(entrees)
    exacts, debuts, autres = [], [], []
    for e in entrees:
        mots = e.recherche.split()
        if q == e.recherche or q in mots:
            exacts.append(e)
        elif e.recherche.startswith(q) or any(m.startswith(q) for m in mots):
            debuts.append(e)
        elif q in e.recherche:
            autres.append(e)
    return exacts + debuts + autres


def positions_depuis_codes(ligne: str) -> Optional[Dict[str, Optional[int]]]:
    """Codes R2 (8 caractères) -> {clé champ: position}."""
    if len(ligne) != len(F.CHAMPS):
        return None
    return {champ.cle: F.position_depuis_code(champ.positions, code)
            for champ, code in zip(F.CHAMPS, ligne)}


def couper_en_deux(texte: str) -> str:
    """Coupe un texte en deux lignes de longueurs aussi proches que possible."""
    mots = texte.split()
    if len(mots) < 2:
        return texte
    meilleur = min(range(1, len(mots)),
                   key=lambda i: abs(len(" ".join(mots[:i])) - len(" ".join(mots[i:]))))
    return " ".join(mots[:meilleur]) + "\n" + " ".join(mots[meilleur:])


def serie_decimale(s: Optional[bytes]) -> str:
    """Numéro de série en décimal, comme Palinc l'affiche. Ordre des octets
    (poids faible d'abord) : hypothèse, comme fia_modules.format_serie."""
    return str(int.from_bytes(s, "little")) if s else ""


def ligne_protocole(valeurs: Dict[str, str], remarque: str,
                    quand: Optional[time.struct_time] = None) -> str:
    """Une ligne au format de Palinc.log (colonnes de largeur fixe)."""
    t = quand or time.localtime()
    return (f"{time.strftime('%d-%m-%y', t)},{time.strftime('%H:%M:%S', t)} ,"
            f"{valeurs['serie']:>9},{valeurs['type']:>3},{valeurs['adresse']:>4},"
            f"{valeurs['pulses']:>3},{valeurs['i_repos']:>6},{valeurs['i_rot']:>6},"
            f"{remarque:<26}")


def ecrire_protocole(chemin: str, valeurs: Dict[str, str], remarque: str) -> None:
    """Ajoute une ligne à Palinc.log (crée le fichier avec son en-tête)."""
    nouveau = not os.path.exists(chemin)
    with open(chemin, "a", encoding="latin-1", errors="replace", newline="") as f:
        if nouveau:
            f.write(ENTETE_PROTOCOLE + "\r\n")
        f.write(ligne_protocole(valeurs, remarque) + "\r\n")


# =========================================================== réglages enregistrés
# Composition en cours et paramètres, gardés d'un lancement à l'autre dans
# %APPDATA%\FlapFlap\reglages.json (~/.config/flapflap hors Windows), jamais
# dans le dossier du dépôt. Composition : numéros de position (null = neutre,
# -1 = module absent @), pas de texte.
VERSION_REGLAGES = 1
DELAI_SAUVEGARDE_MS = 1000           # écriture 1 s après la dernière modification
LIAISONS = {"envoi_seul": LIAISON_ENVOI, "relecture": LIAISON_BIDIR}


def chemin_reglages(plateforme: str = sys.platform, environ=os.environ) -> str:
    if plateforme == "win32" and environ.get("APPDATA"):
        dossier = os.path.join(environ["APPDATA"], "FlapFlap")
    else:
        dossier = os.path.join(os.path.expanduser("~"), ".config", "flapflap")
    return os.path.join(dossier, "reglages.json")


def reglages_defaut() -> dict:
    return {"version": VERSION_REGLAGES, "port": "", "liaison": "envoi_seul",
            "adresse": F.ADRESSE_DEFAUT, "delai_verif": DELAI_VERIF_S, "maintenir": True,
            "theme": "system", "journal_ouvert": False,
            "composition": {c.cle: None for c in F.CHAMPS}}


def _entier(v) -> bool:
    return isinstance(v, int) and not isinstance(v, bool)


def valider_reglages(brut) -> Tuple[dict, List[str]]:
    """Réglages lus -> (réglages complets, erreurs). Une valeur invalide est
    remplacée par sa valeur par défaut et signalée ; les autres sont gardées."""
    r, erreurs = reglages_defaut(), []
    if not isinstance(brut, dict):
        return r, ["contenu inattendu (objet JSON attendu) : valeurs par défaut"]
    regles = {
        "port": lambda v: isinstance(v, str),
        "liaison": lambda v: v in LIAISONS,
        "adresse": lambda v: _entier(v) and 0 <= v <= 255,
        "delai_verif": lambda v: _entier(v) and DELAI_VERIF_MIN_S <= v <= DELAI_VERIF_MAX_S,
        "maintenir": lambda v: isinstance(v, bool),
        "theme": lambda v: v in THEMES.values(),
        "journal_ouvert": lambda v: isinstance(v, bool),
    }
    for cle, valide in regles.items():
        if cle not in brut:
            continue
        if valide(brut[cle]):
            r[cle] = brut[cle]
        else:
            erreurs.append(f"« {cle} » invalide ({brut[cle]!r}) : valeur par défaut "
                           f"({r[cle]!r})")
    compo = brut.get("composition", {})
    if not isinstance(compo, dict):
        erreurs.append("« composition » invalide : affichage neutre")
        compo = {}
    for c in F.CHAMPS:
        if c.cle not in compo:
            continue
        v = compo[c.cle]
        if v is None or (_entier(v) and (v == F.POSITION_ABSENTE or 0 <= v < c.positions)):
            r["composition"][c.cle] = v
        else:
            erreurs.append(f"composition, {c.libelle} : position invalide ({v!r}) : neutre")
    return r, erreurs


def charger_reglages(chemin: str) -> Tuple[dict, List[str]]:
    """Lit le fichier ; absent -> valeurs par défaut sans erreur ; illisible ou
    corrompu -> valeurs par défaut et une erreur (jamais d'exception)."""
    if not os.path.exists(chemin):
        return reglages_defaut(), []
    try:
        with open(chemin, encoding="utf-8") as f:
            brut = json.load(f)
    except (OSError, ValueError, RecursionError) as e:   # ValueError : JSON, UTF-8
        return reglages_defaut(), [f"fichier illisible ou corrompu ({type(e).__name__} : "
                                   f"{e}) : valeurs par défaut"]
    return valider_reglages(brut)


def ecrire_reglages(chemin: str, reglages: dict) -> None:
    """Écriture atomique : fichier temporaire dans le même dossier, fsync, puis
    os.replace() ; une coupure laisse l'ancien fichier ou le nouveau, entier."""
    dossier = os.path.dirname(chemin)
    os.makedirs(dossier, exist_ok=True)
    fd, temporaire = tempfile.mkstemp(prefix=".reglages-", suffix=".tmp", dir=dossier)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            json.dump(reglages, f, ensure_ascii=False, indent=2)
            f.flush()
            os.fsync(f.fileno())
        os.replace(temporaire, chemin)
    except BaseException:
        try:
            os.unlink(temporaire)
        except OSError:
            pass
        raise


# =========================================================== dessin des palettes
class PolicesPalette:
    """Polices du texte des palettes, en cache par (taille, style). Une seule
    instance par fenêtre, partagée par l'aperçu et les sélecteurs."""

    def __init__(self, racine):
        self.racine = racine
        self._polices: Dict[Tuple[int, str], tkfont.Font] = {}
        self.legende = tkfont.Font(root=racine, family="Helvetica", size=10)

    def police(self, taille: int, style: str) -> tkfont.Font:
        cle = (taille, style)
        if cle not in self._polices:
            self._polices[cle] = tkfont.Font(
                root=self.racine, family="Helvetica", size=taille,
                weight="bold", slant="italic" if "italic" in style else "roman")
        return self._polices[cle]

    def ajuster(self, texte: str, largeur: float, hauteur: float, taille_max: int,
                style: str) -> Tuple[str, tkfont.Font]:
        """Plus grande police (mesurée) qui fait tenir le texte dans la case,
        sur une ligne, ou sur deux lignes si la police deviendrait trop petite."""
        def plus_grande(lignes: List[str], hmax: float) -> int:
            for t in range(max(7, taille_max), 6, -1):
                f = self.police(t, style)
                if (max(f.measure(l) for l in lignes) <= largeur
                        and f.metrics("linespace") * len(lignes) <= hmax):
                    return t
            return 7
        t1 = plus_grande([texte], hauteur * 0.9)
        if t1 >= taille_max * 0.62 or " " not in texte:
            return texte, self.police(t1, style)
        deux = couper_en_deux(texte)
        t2 = plus_grande(deux.split("\n"), hauteur * 0.92)
        # à taille égale (police minimale), deux lignes débordent moins qu'une
        deborde = self.police(t1, style).measure(texte) > largeur
        if t2 > t1 or (t2 == t1 and deborde):
            return deux, self.police(t2, style)
        return texte, self.police(t1, style)


def dessiner_oeil(canvas: tk.Canvas, cx: float, cy: float, r: float, couleur: str,
                  tags=()) -> None:
    """Œil stylisé : amande, iris et pupille."""
    canvas.create_oval(cx - 1.6 * r, cy - r, cx + 1.6 * r, cy + r,
                       outline=couleur, width=2, tags=tags)
    canvas.create_oval(cx - 0.62 * r, cy - 0.62 * r, cx + 0.62 * r, cy + 0.62 * r,
                       outline=couleur, width=2, tags=tags)
    canvas.create_oval(cx - 0.28 * r, cy - 0.28 * r, cx + 0.28 * r, cy + 0.28 * r,
                       fill=couleur, outline=couleur, tags=tags)


def dessiner_palette(canvas: tk.Canvas, polices: PolicesPalette, x: float, y: float,
                     w: float, h: float, cle: str, pos: Optional[int], tags=()) -> None:
    """Dessine une palette comme sur le tableau (liste SER, page 3) : couleurs,
    logos en gras italique, œil, zone gauche « R »... Rendu commun à l'aperçu
    du tableau et aux sélecteurs de « Composer l'affichage »."""
    if pos == F.POSITION_ABSENTE:                    # module mis hors service
        canvas.create_rectangle(x, y, x + w, y + h, fill="#3a3a3a", outline=NOIR,
                                stipple="gray50", tags=tags)
        texte = "hors service (@)" if w > 3 * h else "@"
        texte, police = polices.ajuster(texte, w - 8, h, max(7, int(h * 0.3)), "italic")
        canvas.create_text(x + w / 2, y + h / 2, text=texte, fill="#d0d0d0", font=police,
                           justify="center", tags=tags)
        return
    st = style_palette(cle, pos)
    txt = texte_palette(cle, pos)
    vide = not txt and not st["zone_gauche"]
    fond = BLEU_CFF if vide else st["fond"]
    canvas.create_rectangle(x, y, x + w, y + h, fill=fond, outline=NOIR, tags=tags)
    canvas.create_line(x, y + h / 2, x + w, y + h / 2, fill="#11131f", tags=tags)  # pli
    if vide:
        return
    gauche, droite = x + 4, x + w - 4
    if st["zone_gauche"]:                           # « R » noir sur blanc
        zw = h * 0.95
        canvas.create_rectangle(x + 3, y + 3, x + zw, y + h - 3, fill=BLANC, outline="",
                                tags=tags)
        canvas.create_text(x + zw / 2 + 1, y + h / 2, text=st["zone_gauche"], fill=NOIR,
                           font=polices.police(max(7, int(h * 0.5)), "bold"), tags=tags)
        gauche = x + zw + 6
    if st["oeil"]:                                  # pictogramme œil à droite
        zone = h * 1.25
        xo = x + w - zone
        canvas.create_line(xo, y + 3, xo, y + h - 3, fill=st["texte"], width=2, tags=tags)
        dessiner_oeil(canvas, xo + zone / 2, y + h / 2, h * 0.32, st["texte"], tags)
        droite = xo - 4
    if st["cartouche"]:                             # « TGV » + cartouche « Lyria »
        cw = (droite - gauche) * 0.45
        canvas.create_rectangle(droite - cw, y + h * 0.18, droite, y + h * 0.82,
                                fill="#8a8d93", outline="", tags=tags)
        canvas.create_text(droite - cw / 2, y + h / 2, text=st["cartouche"], fill=BLANC,
                           font=polices.police(max(7, int(h * 0.36)), "bold italic"),
                           tags=tags)
        droite = droite - cw - 6
    dispo = max(10.0, droite - gauche - 6)
    # taille maximale ; la mesure réelle (ajuster) garantit que le texte tient
    taille_max = max(7, int(h * (0.56 if st["italique"] else 0.46)))
    style = "bold italic" if st["italique"] else "bold"
    texte, police = polices.ajuster(txt, dispo, h, taille_max, style)
    if cle in ("heure", "minute"):
        canvas.create_text((gauche + droite) / 2, y + h / 2, text=texte, fill=st["texte"],
                           font=police, tags=tags)
    else:
        # textes et logos alignés à gauche, comme sur la liste de sérigraphie
        canvas.create_text(gauche + 4, y + h / 2, text=texte, fill=st["texte"],
                           font=police, anchor="w", justify="left", tags=tags)


# =========================================================== aperçu
class ApercuTableau(tk.Canvas):
    """Dessine une face du tableau P5v(3) comme sur la liste de sérigraphie."""

    def __init__(self, parent, titre: str, polices: Optional[PolicesPalette] = None, **kw):
        super().__init__(parent, height=120, background=CADRE,
                         highlightthickness=0, **kw)
        self.titre = titre
        self.positions: Dict[str, Optional[int]] = {c.cle: None for c in F.CHAMPS}
        self.voie = NUMERO_VOIE
        self.polices = polices or PolicesPalette(self)
        self.bind("<Configure>", lambda e: self.dessiner())

    @property
    def textes(self) -> Dict[str, str]:
        """Textes affichés par module (utile aux tests et au journal)."""
        out = {}
        for c in F.CHAMPS:
            pos = self.positions.get(c.cle)
            out[c.cle] = "" if pos is None else F.texte_position(c, pos)
        return out

    def mettre_a_jour(self, positions: Optional[Dict[str, Optional[int]]],
                      titre: Optional[str] = None) -> None:
        self.positions = positions or {c.cle: None for c in F.CHAMPS}
        if titre is not None:
            self.titre = titre
        self.dessiner()

    # -- géométrie
    def _echelle(self) -> Tuple[float, float, float]:
        w = max(self.winfo_width(), 300)
        h = max(self.winfo_height(), 120)
        marge, haut_titre = 10, 20
        larg_mm = ZONE_GAUCHE_MM + X_DROITE + LARGEUR_738 + 40
        haut_mm = 3 * HAUT_MODULE_MM + 2 * ECART_MM + 40
        s = min((w - 2 * marge) / larg_mm, (h - haut_titre - marge) / haut_mm)
        x0 = (w - larg_mm * s) / 2
        y0 = haut_titre + (h - haut_titre - marge - haut_mm * s) / 2
        return s, x0, y0

    def dessiner(self) -> None:
        self.delete("all")
        self.create_text(10, 4, anchor="nw", text=self.titre, fill="#9aa0b5",
                         font=("Helvetica", 9))
        s, x0, y0 = self._echelle()
        larg_mm = ZONE_GAUCHE_MM + X_DROITE + LARGEUR_738 + 40
        haut_mm = 3 * HAUT_MODULE_MM + 2 * ECART_MM + 40
        # boîtier
        self.create_rectangle(x0, y0, x0 + larg_mm * s, y0 + haut_mm * s,
                              fill="#0d0e11", outline="#3a3d45", width=2)
        self._dessiner_plaque(x0 + 20 * s, y0 + 20 * s, (haut_mm - 40) * s, s)
        # séparation zone gauche / modules
        xs = x0 + (20 + ZONE_GAUCHE_MM) * s
        self.create_line(xs, y0 + 8 * s, xs, y0 + (haut_mm - 8) * s, fill="#3a3d45", width=2)
        xm = xs + 10 * s                      # origine de la zone des modules
        ym = y0 + 20 * s
        # bande fixe entre minute et retard (ligne 1)
        a, b = CACHE_LIGNE1
        self.create_rectangle(xm + a * s, ym, xm + b * s, ym + HAUT_MODULE_MM * s,
                              fill="#25272e", outline="")
        for cle, (ligne, x, largeur) in DISPOSITION.items():
            gx = xm + x * s
            gy = ym + ligne * (HAUT_MODULE_MM + ECART_MM) * s
            dessiner_palette(self, self.polices, gx, gy, largeur * s, HAUT_MODULE_MM * s,
                             cle, self.positions.get(cle))


    def _dessiner_plaque(self, x: float, y: float, hauteur: float, s: float) -> None:
        """Zone gauche bleue, cadre blanc arrondi, « Voie » et le numéro
        (rendu.ts, planPlaque : même dessin). (x, y) : coin haut gauche de la zone."""
        p = PLAQUE_MM
        self.create_rectangle(x, y, x + ZONE_GAUCHE_MM * s, y + hauteur, fill=BLEU_CFF, outline="")
        gx = x + (ZONE_GAUCHE_MM - p["cote"]) / 2 * s
        gy = y + p["sous_module"] * s
        # milieu du trait : Tk le dessine moitié dedans, moitié dehors
        a, b, r = p["trait"] / 2, p["cote"] - p["trait"] / 2, p["rayon"] - p["trait"] / 2
        points = []
        for cx, cy, depart in ((b - r, b - r, 0), (a + r, b - r, 90), (a + r, a + r, 180), (b - r, a + r, 270)):
            for angle in range(depart, depart + 91, 15):
                points += [gx + (cx + r * math.cos(math.radians(angle))) * s,
                           gy + (cy + r * math.sin(math.radians(angle))) * s]
        self.create_polygon(points, fill=BLEU_CFF, outline=BLANC, width=max(1.0, p["trait"] * s))

        def ecrire(texte: str, corps: float, cx: float, base: float, ancre: str) -> None:
            # taille négative : en pixels ; Tk n'a pas d'ancre sur la ligne de base
            f = self.polices.police(-max(1, round(corps * s)), "bold")
            self.create_text(gx + cx * s, gy + base * s - f.metrics("ascent"), text=texte,
                             fill=BLANC, font=f, anchor=ancre)

        ecrire(MOT_VOIE, p["mot_corps"], p["mot_x"], p["mot_base"], "nw")
        if self.voie:
            large = self.polices.police(-1000, "bold").measure(self.voie) / 1000 * p["numero_corps"]
            corps = p["numero_corps"] * min(1.0, p["numero_large"] / large)
            ecrire(self.voie, corps, p["cote"] / 2, p["numero_base"], "n")


# =========================================================== petits widgets
def appliquer_theme() -> None:
    """Thème « blue » de CustomTkinter, recoloré avec l'unique couleur d'accent.
    À appeler avant de créer les widgets."""
    ctk.set_default_color_theme("blue")
    t = ctk.ThemeManager.theme
    for nom in ("CTkButton", "CTkCheckBox", "CTkRadioButton"):
        t[nom]["fg_color"], t[nom]["hover_color"] = list(ACCENT), list(ACCENT_SURVOL)
    t["CTkButton"]["text_color_disabled"] = ["gray52", "gray55"]
    t["CTkSegmentedButton"]["selected_color"] = list(ACCENT)
    t["CTkSegmentedButton"]["selected_hover_color"] = list(ACCENT_SURVOL)
    t["CTkOptionMenu"]["fg_color"] = list(ACCENT)
    t["CTkOptionMenu"]["button_color"] = list(ACCENT_SURVOL)
    t["CTkSwitch"]["progress_color"] = list(ACCENT)
    t["CTkProgressBar"]["progress_color"] = list(ACCENT)
    t["CTkSlider"]["button_color"] = list(ACCENT)
    t["CTkSlider"]["button_hover_color"] = list(ACCENT_SURVOL)


def carte(parent, **kw) -> ctk.CTkFrame:
    """Cadre « carte » : fond uni et bord fin, le même partout."""
    return ctk.CTkFrame(parent, **{"fg_color": FOND_CARTE, "corner_radius": 8,
                                   "border_width": 1, "border_color": BORD, **kw})


def titre(parent, texte: str, taille: int = 15) -> ctk.CTkLabel:
    return ctk.CTkLabel(parent, text=texte, anchor="w",
                        font=ctk.CTkFont(size=taille, weight="bold"))


def bouton(parent, texte: str, commande: Callable[[], None], principal: bool = False,
           **kw) -> ctk.CTkButton:
    """Bouton principal (couleur d'accent) ou secondaire (contour discret)."""
    style = {} if principal else STYLE_SECONDAIRE
    return ctk.CTkButton(parent, text=texte, command=commande, **{**style, **kw})


def resume_alerte(texte: str, longueur: int = 90) -> str:
    """Début d'une alerte (jusqu'au premier « : »), pour la barre d'état."""
    t = texte.split(" : ", 1)[0].strip()
    return t if len(t) <= longueur else t[:longueur - 1] + "…"


class ChampNombre(ctk.CTkFrame):
    """Champ numérique avec boutons − / + (remplace le Spinbox de Tkinter).
    Une valeur tapée est ramenée dans [mini, maxi] (Entrée ou sortie du champ)."""

    def __init__(self, master, variable: tk.StringVar, mini: int, maxi: int,
                 largeur: int = 56, command: Optional[Callable[[], None]] = None,
                 defaut: Optional[int] = None):
        super().__init__(master, fg_color="transparent")
        self.variable, self.mini, self.maxi, self.command = variable, mini, maxi, command
        self.defaut = mini if defaut is None else defaut
        self.bt_moins = ctk.CTkButton(self, text="−", width=28, command=lambda: self._pas(-1),
                                      **STYLE_SECONDAIRE)
        self.bt_moins.pack(side="left")
        self.entree = ctk.CTkEntry(self, textvariable=variable, width=largeur, justify="center")
        self.entree.pack(side="left", padx=ESP // 2)
        self.bt_plus = ctk.CTkButton(self, text="+", width=28, command=lambda: self._pas(1),
                                     **STYLE_SECONDAIRE)
        self.bt_plus.pack(side="left")
        self.entree.bind("<FocusOut>", lambda e: self.normaliser())
        self.entree.bind("<Return>", lambda e: self.normaliser())

    def normaliser(self) -> int:
        """Valeur entière dans [mini, maxi] (défaut si illisible), réécrite dans le champ."""
        try:
            v = min(self.maxi, max(self.mini, int(self.variable.get())))
        except ValueError:
            v = self.defaut
        if self.variable.get() != str(v):
            self.variable.set(str(v))
        return v

    def _pas(self, delta: int) -> None:
        try:
            v = int(self.variable.get())
        except ValueError:
            v = self.mini
        self.variable.set(str(min(self.maxi, max(self.mini, v + delta))))
        if self.command:
            self.command()

    def configure_etat(self, etat: str) -> None:
        for w in (self.bt_moins, self.entree, self.bt_plus):
            w.configure(state=etat)


def couleur_mode(couleur):
    """Couleur (clair, sombre) -> chaîne pour un widget Tk (canvas)."""
    if isinstance(couleur, (tuple, list)):
        return couleur[1 if ctk.get_appearance_mode() == "Dark" else 0]
    return couleur


def largeur_palette(cle: str, hauteur: float) -> int:
    """Largeur d'une palette aux proportions réelles du module (140 mm de haut)."""
    return round(hauteur * DISPOSITION[cle][2] / HAUT_MODULE_MM)


class SelecteurPalette(ctk.CTkFrame):
    """Bouton d'un champ de « Composer l'affichage » : la palette choisie,
    dessinée comme sur le tableau. Clic, Entrée, ↓ ou une lettre ouvrent la
    liste déroulante (la lettre devient la recherche)."""

    def __init__(self, master, champ: F.Champ, polices: PolicesPalette,
                 ouvrir: Callable[["SelecteurPalette", str], None],
                 au_changement: Callable[[], None], legende: bool = True):
        super().__init__(master, fg_color=FOND_CARTE, border_width=1, border_color=BORD,
                         corner_radius=6)
        self.champ, self.polices = champ, polices
        self.entrees = entrees_champ(champ)
        self._ouvrir, self.au_changement = ouvrir, au_changement
        self.position = champ.positions - 1          # neutre
        s = ctk.ScalingTracker.get_widget_scaling(self)
        self.h = round(HAUT_PALETTE_BOUTON * s)
        self.w = largeur_palette(champ.cle, self.h)
        self.canvas = tk.Canvas(self, width=self.w, height=self.h, highlightthickness=0, bd=0,
                                takefocus=1, background=BLEU_CFF, cursor="hand2")
        self.canvas.grid(row=0, column=0, padx=(round(5 * s), round(6 * s)), pady=round(4 * s))
        self.lb_legende = ctk.CTkLabel(self, text="", width=44 if legende else 0, anchor="w",
                                       text_color=TEXTE_DISCRET, font=ctk.CTkFont(size=12))
        if legende:
            self.lb_legende.grid(row=0, column=1)
        self.lb_fleche = ctk.CTkLabel(self, text="▾", width=14, text_color=TEXTE_DISCRET)
        self.lb_fleche.grid(row=0, column=2, padx=(0, ESP))
        for w in (self, self.canvas, self.lb_legende, self.lb_fleche):
            w.bind("<Button-1>", lambda e: self.ouvrir())
        self.canvas.bind("<Key>", self._touche)
        self.canvas.bind("<FocusIn>", lambda e: self.configure(border_color=ACCENT))
        self.canvas.bind("<FocusOut>", lambda e: self.configure(border_color=BORD))
        self.dessiner()

    @property
    def entree(self) -> Optional[Entree]:
        return next((e for e in self.entrees if e.position == self.position), None)

    def ouvrir(self, texte: str = "") -> None:
        self.canvas.focus_set()
        self._ouvrir(self, texte)

    def choisir(self, position: int) -> None:
        """Choisit une palette (position, comme dans le message) et recompose."""
        self.position = position
        self.dessiner()
        self.au_changement()

    def dessiner(self) -> None:
        self.canvas.delete("all")
        dessiner_palette(self.canvas, self.polices, 0, 0, self.w - 1, self.h - 1,
                         self.champ.cle, self.position)
        e = self.entree
        self.lb_legende.configure(text=e.legende if e else f"#{self.position}")

    def _touche(self, evt) -> Optional[str]:
        if evt.keysym in ("Return", "KP_Enter", "Down", "space", "F4"):
            self.ouvrir()
            return "break"
        if evt.char and evt.char.isprintable() and not evt.char.isspace():
            self.ouvrir(evt.char)
            return "break"
        return None


class ListePalettes(ctk.CTkFrame):
    """Liste déroulante des palettes d'un champ, dessinées comme sur le tableau,
    avec recherche et navigation au clavier (↑ ↓ Pg↑ Pg↓ Entrée Échap).

    Calque posé sur la fenêtre (pas de fenêtre séparée, pas de tk.Menu). Un seul
    tk.Canvas : seules les lignes visibles sont dessinées, puis gardées en cache
    tant que le filtre ne change pas."""

    def __init__(self, app: "Application", polices: PolicesPalette):
        super().__init__(app, fg_color=FOND_CARTE, corner_radius=8, border_width=1,
                         border_color=BORD)
        self.app, self.polices = app, polices
        self.selecteur: Optional[SelecteurPalette] = None
        self.visibles: List[Entree] = []
        self.dessinees: set = set()
        self.surligne = 0
        self.haut_vue = self.larg_vue = 0     # taille visible du canvas (px)
        self.reste_molette = 0.0              # fraction de ligne pas encore défilée
        s = ctk.ScalingTracker.get_widget_scaling(app)
        self.hl = round(HAUT_LIGNE_LISTE * s)          # hauteur d'une ligne (px)
        self.hp = round(HAUT_PALETTE_LISTE * s)        # hauteur d'une palette (px)
        self.marge = round(ESP * s)
        self.grid_propagate(False)
        self.grid_columnconfigure(0, weight=1)
        self.grid_rowconfigure(1, weight=1)
        self.recherche = ctk.CTkEntry(self, placeholder_text="Rechercher…", height=30)
        self.recherche.grid(row=0, column=0, columnspan=2, sticky="ew", padx=ESP, pady=ESP)
        self.canvas = tk.Canvas(self, highlightthickness=0, bd=0, yscrollincrement=self.hl)
        self.canvas.grid(row=1, column=0, sticky="nsew", padx=(ESP, 0), pady=(0, ESP))
        self.barre = ctk.CTkScrollbar(self, command=self.canvas.yview)
        self.barre.grid(row=1, column=1, sticky="ns", padx=(0, ESP // 2), pady=(0, ESP))
        self.canvas.configure(yscrollcommand=self._defilement)
        self.recherche.bind("<KeyRelease>", self._frappe)
        for touche in ("<Up>", "<Down>", "<Prior>", "<Next>", "<Return>", "<KP_Enter>",
                       "<Escape>", "<Tab>"):
            self.recherche.bind(touche, lambda e: self.touche(e.keysym))
        self.canvas.bind("<Motion>", lambda e: self._surligner(self._ligne_en(e.y)))
        self.canvas.bind("<Button-1>", self._clic)
        self.a_la_fermeture = self._fermee

    # -- ouverture
    def preparer(self, sel: SelecteurPalette, texte: str = "",
                 lignes_max: int = LIGNES_LISTE_MAX) -> Tuple[int, int]:
        """Prépare la liste pour un sélecteur ; renvoie (largeur, hauteur)
        logiques du calque (lignes_max lignes visibles au plus)."""
        self.selecteur = sel
        self.canvas.configure(background=couleur_mode(FOND_CARTE))
        self.recherche.delete(0, "end")
        if texte:
            self.recherche.insert(0, texte)
            self.recherche.icursor("end")
        s = ctk.ScalingTracker.get_widget_scaling(self.app)
        largeur = max(240, round((largeur_palette(sel.champ.cle, self.hp) + 2 * self.marge)
                                 / s) + 80)
        n = min(lignes_max, len(sel.entrees))
        hauteur = ENTETE_LISTE + n * HAUT_LIGNE_LISTE
        self.haut_vue = n * self.hl
        self.larg_vue = round((largeur - 2 * ESP - 16) * s)
        self.configure(width=largeur, height=hauteur)
        self._filtrer(garder_choix=not texte)
        return largeur, hauteur

    def _filtrer(self, garder_choix: bool = False) -> None:
        sel = self.selecteur
        self.visibles = filtrer_entrees(sel.entrees, self.recherche.get())
        self.canvas.delete("all")
        self.dessinees.clear()
        largeur = self.canvas.winfo_width() if self.canvas.winfo_width() > 1 else 400
        self.canvas.configure(scrollregion=(0, 0, largeur, max(1, len(self.visibles)) * self.hl))
        self.canvas.yview_moveto(0)
        self.canvas.create_rectangle(0, 0, 0, 0, outline=couleur_mode(ACCENT), width=2,
                                     tags="surligne")
        if not self.visibles:
            self.canvas.create_text(self.marge, self.hl / 2, anchor="w", text="Aucune palette",
                                    fill=couleur_mode(TEXTE_DISCRET), font=self.polices.legende)
            return
        i = 0
        if garder_choix:
            i = next((k for k, e in enumerate(self.visibles) if e.position == sel.position), 0)
        self._dessiner_visibles()
        self._surligner(i)

    def _frappe(self, evt) -> None:
        if evt.keysym in ("Up", "Down", "Prior", "Next", "Return", "KP_Enter", "Escape", "Tab"):
            return
        if not evt.char and evt.keysym not in ("BackSpace", "Delete"):
            return                                  # Maj, Ctrl... seules : rien à filtrer
        self._filtrer()

    # -- dessin (lignes visibles seulement)
    def _defilement(self, debut, fin) -> None:
        self.barre.set(debut, fin)
        self._dessiner_visibles()

    def _dessiner_visibles(self) -> None:
        if not self.visibles:
            return
        haut = self.haut_vue
        y0 = self.canvas.canvasy(0)
        for i in range(max(0, int(y0 // self.hl)),
                       min(len(self.visibles), int((y0 + haut) // self.hl) + 1)):
            if i not in self.dessinees:
                self._dessiner_ligne(i)
                self.dessinees.add(i)
        self.canvas.tag_raise("surligne")

    def _dessiner_ligne(self, i: int) -> None:
        e = self.visibles[i]
        y = i * self.hl
        tag = f"l{i}"
        hp, m = self.hp, self.marge
        wp = largeur_palette(self.selecteur.champ.cle, hp)
        yp = y + (self.hl - hp) / 2
        if e.position == self.selecteur.position:    # palette actuelle : trait d'accent
            self.canvas.create_rectangle(2, yp, 5, yp + hp, fill=couleur_mode(ACCENT),
                                         outline="", tags=tag)
        dessiner_palette(self.canvas, self.polices, m, yp, wp, hp, self.selecteur.champ.cle,
                         e.position, tags=tag)
        self.canvas.create_text(m + wp + m, y + self.hl / 2, anchor="w", text=e.legende,
                                fill=couleur_mode(TEXTE_DISCRET), font=self.polices.legende,
                                tags=tag)

    # -- clavier et souris
    def _ligne_en(self, y: int) -> int:
        return int(self.canvas.canvasy(y) // self.hl)

    def _surligner(self, i: int) -> None:
        if not self.visibles:
            return
        i = max(0, min(len(self.visibles) - 1, i))
        self.surligne = i
        largeur = self.canvas.winfo_width() if self.canvas.winfo_width() > 1 else self.larg_vue
        self.canvas.coords("surligne", 1, i * self.hl + 1, largeur - 2, (i + 1) * self.hl - 1)
        self.canvas.tag_raise("surligne")
        self._montrer_ligne(i)

    def _montrer_ligne(self, i: int) -> None:
        """Fait défiler pour que la ligne i soit visible."""
        total = len(self.visibles) * self.hl
        haut = self.haut_vue
        y0 = self.canvas.canvasy(0)
        if i * self.hl < y0:
            self.canvas.yview_moveto(i * self.hl / total)
        elif (i + 1) * self.hl > y0 + haut:
            self.canvas.yview_moveto(((i + 1) * self.hl - haut) / total)
        self._dessiner_visibles()

    def defiler(self, delta: float) -> None:
        """Défile de delta, en unités de molette Windows (120 par cran, négatif
        = vers le bas) : 40 unités = une ligne, comme la barre de défilement de
        CustomTkinter. Les petits pas du pavé tactile s'additionnent. La ligne
        sous le pointeur est ensuite surlignée."""
        self.reste_molette -= delta / 40
        lignes = int(self.reste_molette)
        if not lignes:
            return
        self.reste_molette -= lignes
        self.canvas.yview_scroll(lignes, "units")
        x = self.canvas.winfo_pointerx() - self.canvas.winfo_rootx()
        y = self.canvas.winfo_pointery() - self.canvas.winfo_rooty()
        if 0 <= x < self.canvas.winfo_width() and 0 <= y < self.canvas.winfo_height():
            self._surligner(self._ligne_en(y))

    def _clic(self, evt) -> None:
        i = self._ligne_en(evt.y)
        if 0 <= i < len(self.visibles):
            self.choisir(i)

    def touche(self, nom: str) -> str:
        """Touche dans le champ de recherche (aussi appelée par les tests)."""
        page = max(1, LIGNES_LISTE_MAX - 1)
        if nom == "Down":
            self._surligner(self.surligne + 1)
        elif nom == "Up":
            self._surligner(self.surligne - 1)
        elif nom == "Next":
            self._surligner(self.surligne + page)
        elif nom == "Prior":
            self._surligner(self.surligne - page)
        elif nom in ("Return", "KP_Enter", "Tab"):
            if self.visibles:
                self.choisir(self.surligne)
        elif nom == "Escape":
            sel = self.selecteur
            self.app._fermer_calque()
            if sel is not None:
                sel.canvas.focus_set()
        return "break"

    def taper(self, texte: str) -> None:
        """Remplace la recherche (comme une frappe au clavier)."""
        self.recherche.delete(0, "end")
        self.recherche.insert(0, texte)
        self._filtrer()

    def choisir(self, i: int) -> None:
        sel, e = self.selecteur, self.visibles[i]
        self.app._fermer_calque()
        sel.canvas.focus_set()
        sel.choisir(e.position)

    def _fermee(self) -> None:
        self.canvas.delete("all")
        self.dessinees.clear()


# =========================================================== application
class Application(ctk.CTk):
    def __init__(self, fichier_reglages: Optional[str] = None):
        appliquer_theme()
        fichier = fichier_reglages or chemin_reglages()
        reglages, erreurs = charger_reglages(fichier)
        ctk.set_appearance_mode(reglages["theme"])    # avant les widgets : pas de clignotement
        super().__init__(fg_color=FOND_FENETRE)
        self.fichier_reglages = fichier
        self.title("FLAPFLAP — Sierre, voie 3")
        self.geometry("1280x860")
        self.minsize(1100, 700)

        self.lien = None                         # F.Liaison ou M.BusModules
        self.cible_connectee: Optional[str] = None
        self.verrou = threading.Lock()           # une seule opération série à la fois
        self.file_ui: "queue.Queue[Callable[[], None]]" = queue.Queue()
        self.occupe = False
        self.recherche_en_cours: Optional[str] = None   # "tableau" | "modules"
        self.arret_recherche = threading.Event()
        self.derniere_trame: Optional[bytes] = None
        self.id_maintien: Optional[str] = None
        self.id_file: Optional[str] = None
        self.vue = VUE_AFFICHAGE
        self.calque: Optional[ctk.CTkFrame] = None      # panneau ou liste ouverte
        self.calque_declencheur = None
        self.journal_ouvert = False
        self.id_sauvegarde: Optional[str] = None

        self._construire()
        self._appliquer_reglages(reglages)
        self._rafraichir_ports()
        self.montrer_vue(VUE_AFFICHAGE)          # au démarrage : toujours Affichage
        self._changer_liaison()
        self.composer()
        for e in erreurs:
            self.log(f"Réglages ({self.fichier_reglages}) : {e}", "alerte")
        self._suivre_reglages()
        self.id_file = self.after(100, self._vider_file_ui)
        self.protocol("WM_DELETE_WINDOW", self.quitter)

    # ================================================================== UI
    def _construire(self) -> None:
        self.grid_columnconfigure(0, weight=1)
        self.grid_rowconfigure(1, weight=10)     # vues ; le journal (ligne 2) prend le reste
        self.grid_rowconfigure(2, weight=1)
        self.mono = ctk.CTkFont(family="Consolas", size=12)
        self.polices = PolicesPalette(self)      # partagées : aperçu et sélecteurs
        self._creer_variables()
        self._construire_entete()

        # --- vues : un cadre par vue dans la même case, un seul visible
        self.zone = ctk.CTkFrame(self, fg_color="transparent", corner_radius=0)
        self.zone.grid(row=1, column=0, sticky="nsew")
        self.zone.grid_columnconfigure(0, weight=1)
        self.zone.grid_rowconfigure(0, weight=1)
        self.vues: Dict[str, ctk.CTkFrame] = {}
        for cle in VUES:
            cadre = ctk.CTkFrame(self.zone, fg_color="transparent", corner_radius=0)
            cadre.grid(row=0, column=0, sticky="nsew", padx=2 * ESP, pady=2 * ESP)
            self.vues[cle] = cadre
        pad = {"padx": 2 * ESP, "pady": ESP // 2}
        self._construire_affichage(self.vues[VUE_AFFICHAGE], pad, self.mono)
        self._construire_modules(self.vues[VUE_MODULES], pad, self.mono)

        self._construire_journal()
        self._construire_barre_etat()
        # calques : posés par-dessus la fenêtre (place), sans changer sa taille
        self._construire_parametres()
        self._construire_menu_vues()
        self._construire_aide()
        self.liste_palettes = ListePalettes(self, self.polices)
        self.bind_all("<Button-1>", self._clic_global, add="+")
        self.bind_all("<MouseWheel>", self._molette, add="+")
        self.bind_all("<Button-4>", lambda e: self._molette(e, 120), add="+")     # X11
        self.bind_all("<Button-5>", lambda e: self._molette(e, -120), add="+")
        try:
            self.bind_all("<TouchpadScroll>", self._molette_fine, add="+")
        except tk.TclError:
            pass                         # Tk 8.6 : pas d'événement pavé tactile séparé
        self.bind("<Escape>", lambda e: self._fermer_calque())
        for v in (self.var_port, self.var_baud, self.var_format, self.var_liaison,
                  self.var_adresse):
            v.trace_add("write", lambda *a: self._maj_resume())

    def _creer_variables(self) -> None:
        self.var_port = tk.StringVar()
        self.var_baud = tk.StringVar(value="9600")
        self.var_format = tk.StringVar(value="7E1")
        self.var_liaison = tk.StringVar(value=LIAISON_ENVOI)
        self.var_adresse = tk.StringVar(value=str(F.ADRESSE_DEFAUT))
        # Palinc_Test lève RTS uniquement pendant l'émission ; sur le tableau de
        # Sierre, c'est RTS levé en permanence qui fonctionne (défaut).
        self.var_rts = tk.BooleanVar(value=False)
        self.var_verifier = tk.BooleanVar(value=True)
        self.var_delai_verif = tk.StringVar(value=str(DELAI_VERIF_S))
        self.var_maintenir = tk.BooleanVar(value=True)
        self.var_theme = tk.StringVar(value="Système")
        self.var_detail = tk.BooleanVar(value=False)

    def _construire_entete(self) -> None:
        e = ctk.CTkFrame(self, corner_radius=0, fg_color=FOND_CARTE)
        e.grid(row=0, column=0, sticky="ew")
        e.grid_columnconfigure(3, weight=1)
        self.entete = e
        self.bt_menu = ctk.CTkButton(e, text="☰", width=36, height=32,
                                     font=ctk.CTkFont(size=18), command=self.basculer_parametres,
                                     **STYLE_DISCRET)
        self.bt_menu.grid(row=0, column=0, padx=(ESP, ESP // 2), pady=ESP)
        ctk.CTkLabel(e, text="FLAPFLAP — Sierre, voie 3", font=ctk.CTkFont(size=16, weight="bold")
                     ).grid(row=0, column=1, padx=(0, 3 * ESP))
        self.bt_vue = bouton(e, "", self.basculer_menu_vues, width=250, height=32, anchor="w")
        self.bt_vue.grid(row=0, column=2)
        self.lb_etat = ctk.CTkLabel(e, text="● déconnecté", text_color=ROUGE)
        self.lb_etat.grid(row=0, column=4, padx=2 * ESP)
        self.bt_connecter = ctk.CTkButton(e, text="Connecter", width=130, height=32,
                                          command=self.basculer_connexion)
        self.bt_connecter.grid(row=0, column=5, padx=(0, 2 * ESP), pady=ESP)
        ctk.CTkFrame(e, height=1, corner_radius=0, fg_color=BORD
                     ).grid(row=1, column=0, columnspan=6, sticky="ew")

    def _construire_journal(self) -> None:
        """Journal repliable (bouton « Journal » de la barre d'état)."""
        jr = ctk.CTkFrame(self, corner_radius=0, fg_color=FOND_CARTE)
        jr.grid_columnconfigure(0, weight=1)
        jr.grid_rowconfigure(1, weight=1)        # le texte prend la hauteur laissée
        self.cadre_journal = jr
        ctk.CTkFrame(jr, height=1, corner_radius=0, fg_color=BORD
                     ).grid(row=0, column=0, columnspan=2, sticky="ew")
        self.journal_txt = ctk.CTkTextbox(jr, height=150, font=self.mono, state="disabled",
                                          fg_color=FOND_FENETRE)
        self.journal_txt.grid(row=1, column=0, sticky="nsew", padx=(2 * ESP, ESP), pady=ESP)
        cote = ctk.CTkFrame(jr, fg_color="transparent")
        cote.grid(row=1, column=1, sticky="n", padx=(0, 2 * ESP), pady=ESP)
        ctk.CTkCheckBox(cote, text="Détail (octets)", variable=self.var_detail,
                        command=self._maj_detail).pack(anchor="w")
        bouton(cote, "Effacer le journal", self._vider_journal, width=140, height=26
               ).pack(anchor="w", pady=(ESP, 0))
        self._couleurs_journal()

    def _construire_barre_etat(self) -> None:
        b = ctk.CTkFrame(self, corner_radius=0, fg_color=FOND_CARTE)
        b.grid(row=3, column=0, sticky="ew")
        b.grid_columnconfigure(2, weight=1)
        self.barre = b
        ctk.CTkFrame(b, height=1, corner_radius=0, fg_color=BORD
                     ).grid(row=0, column=0, columnspan=5, sticky="ew")
        self.bt_journal = ctk.CTkButton(b, text="▸ Journal", width=96, height=24, anchor="w",
                                        command=self.basculer_journal, **STYLE_DISCRET)
        self.bt_journal.grid(row=1, column=0, padx=(ESP, 0), pady=ESP // 2)
        self.lb_alerte = ctk.CTkLabel(b, text="", text_color=ROUGE, anchor="w",
                                      font=ctk.CTkFont(weight="bold"), cursor="hand2")
        self.lb_alerte.grid(row=1, column=1, sticky="w", padx=(ESP, 0))
        self.lb_alerte.grid_remove()
        self.lb_alerte.bind("<Button-1>", lambda e: self.basculer_journal(True))
        self.lb_statut = ctk.CTkLabel(b, text="Prêt.", anchor="w", text_color=TEXTE_DISCRET)
        self.lb_statut.grid(row=1, column=2, sticky="ew", padx=ESP)
        self.lb_resume = ctk.CTkLabel(b, text="", text_color=TEXTE_DISCRET)
        self.lb_resume.grid(row=1, column=3, padx=ESP)
        self.bt_aide = bouton(b, "?", self.basculer_aide, width=26, height=24)
        self.bt_aide.grid(row=1, column=4, padx=(0, ESP))

    def _construire_parametres(self) -> None:
        """Panneau latéral « Paramètres » (bouton ☰), rangé en sections."""
        p = ctk.CTkFrame(self, width=LARGEUR_PANNEAU, corner_radius=0, fg_color=FOND_CARTE,
                         border_width=1, border_color=BORD)
        p.grid_propagate(False)                  # largeur fixe, hauteur = zone des vues
        p.grid_columnconfigure(1, weight=1)
        self.panneau = p
        rang = [0]

        def suivante() -> int:
            rang[0] += 1
            return rang[0]

        def section(texte: str) -> None:
            ctk.CTkLabel(p, text=texte.upper(), anchor="w", text_color=TEXTE_DISCRET,
                         font=ctk.CTkFont(size=11, weight="bold")
                         ).grid(row=suivante(), column=0, columnspan=2, sticky="w",
                                padx=2 * ESP, pady=(2 * ESP, ESP // 2))

        def champ(libelle: str, widget, haut: bool = False) -> None:
            r = suivante()
            ctk.CTkLabel(p, text=libelle, anchor="w"
                         ).grid(row=r, column=0, sticky="nw" if haut else "w",
                                padx=(2 * ESP, ESP), pady=ESP // 2)
            widget.grid(row=r, column=1, sticky="w", padx=(0, 2 * ESP), pady=ESP // 2)

        def ligne(widget, **kw) -> None:
            widget.grid(row=suivante(), column=0, columnspan=2, sticky="ew",
                        padx=2 * ESP, pady=ESP // 2, **kw)

        titre(p, "Paramètres").grid(row=0, column=0, columnspan=2, sticky="w",
                                    padx=2 * ESP, pady=(2 * ESP, 0))
        section("Connexion")
        fr = ctk.CTkFrame(p, fg_color="transparent")
        self.cb_port = ctk.CTkComboBox(fr, variable=self.var_port, width=184, values=[])
        self.cb_port.pack(side="left")
        self.bt_ports = bouton(fr, "↻", self._rafraichir_ports, width=32)
        self.bt_ports.pack(side="left", padx=(ESP // 2, 0))
        champ("Port", fr)
        fr = ctk.CTkFrame(p, fg_color="transparent")
        self.om_baud = ctk.CTkOptionMenu(fr, variable=self.var_baud, width=110, **STYLE_MENU,
                                         values=["1200", "2400", "4800", "7200", "9600",
                                                 "14400", "19200"])
        self.om_baud.pack(side="left")
        self.om_format = ctk.CTkOptionMenu(fr, variable=self.var_format, width=80, **STYLE_MENU,
                                           values=["7E1", "8N1", "8N2", "7O1", "8E1"])
        self.om_format.pack(side="left", padx=(ESP, 0))
        champ("Vitesse", fr)
        fr = ctk.CTkFrame(p, fg_color="transparent")
        self.rb_liaison = []
        for v in (LIAISON_ENVOI, LIAISON_BIDIR):
            rb = ctk.CTkRadioButton(fr, text=v, value=v, variable=self.var_liaison,
                                    command=self._changer_liaison,
                                    radiobutton_width=18, radiobutton_height=18)
            rb.pack(anchor="w", pady=(0, ESP // 2))
            self.rb_liaison.append(rb)
        champ("Liaison", fr, haut=True)
        self.ch_adresse = ChampNombre(p, self.var_adresse, 0, 255, defaut=F.ADRESSE_DEFAUT)
        champ("Adresse", self.ch_adresse)
        self.ck_rts = ctk.CTkCheckBox(p, text="RTS seulement pendant l'émission",
                                      variable=self.var_rts)
        ligne(self.ck_rts)

        section("Affichage")
        fr = ctk.CTkFrame(p, fg_color="transparent")
        self.ck_verifier = ctk.CTkCheckBox(fr, text="Vérifier après", variable=self.var_verifier)
        self.ck_verifier.pack(side="left")
        self.ch_delai = ChampNombre(fr, self.var_delai_verif, DELAI_VERIF_MIN_S,
                                    DELAI_VERIF_MAX_S, largeur=44, defaut=DELAI_VERIF_S)
        self.ch_delai.pack(side="left", padx=(ESP // 2, ESP // 2))
        ctk.CTkLabel(fr, text="s").pack(side="left")
        ligne(fr)
        self.ck_maintenir = ctk.CTkCheckBox(p, text="Maintenir l'affichage",
                                            variable=self.var_maintenir,
                                            command=self._planifier_maintien)
        ligne(self.ck_maintenir)

        section("Maintenance")
        self.bt_reinit = bouton(p, "Réinitialiser (BREAK)", self.reinitialiser)
        ligne(self.bt_reinit)
        self.bt_chercher = bouton(p, "Chercher l'adresse du tableau", self.chercher_tableau)
        ligne(self.bt_chercher)

        section("Thème")
        self.seg_theme = ctk.CTkSegmentedButton(p, values=list(THEMES), variable=self.var_theme,
                                                command=self._changer_theme)
        ligne(self.seg_theme)

    def _construire_menu_vues(self) -> None:
        """Menu « Vue ▾ » de l'en-tête (widgets CustomTkinter, pas de tk.Menu)."""
        m = carte(self)
        self.menu_vues = m
        self.entrees_vues: Dict[str, ctk.CTkButton] = {}
        for i, (cle, nom) in enumerate(VUES.items()):
            b = ctk.CTkButton(m, text=nom, anchor="w", width=242, height=32,
                              command=lambda c=cle: (self._fermer_calque(), self.montrer_vue(c)),
                              **STYLE_DISCRET)
            b.grid(row=i, column=0, sticky="ew", padx=ESP // 2,
                   pady=(ESP // 2 if i == 0 else 0, ESP // 2 if i == len(VUES) - 1 else 0))
            self.entrees_vues[cle] = b

    def _construire_aide(self) -> None:
        a = carte(self)
        self.aide = a
        self.lb_aide_titre = titre(a, "", 14)
        self.lb_aide_titre.grid(row=0, column=0, sticky="w", padx=2 * ESP, pady=(2 * ESP, ESP))
        self.lb_aide = ctk.CTkLabel(a, text="", wraplength=420, justify="left", anchor="w")
        self.lb_aide.grid(row=1, column=0, sticky="w", padx=2 * ESP, pady=(0, 2 * ESP))

    def _construire_affichage(self, vue, pad: dict, mono) -> None:
        vue.grid_columnconfigure(1, weight=1)
        vue.grid_rowconfigure(0, weight=1)

        comp = carte(vue)
        comp.grid(row=0, column=0, sticky="nsw", padx=(0, 2 * ESP))
        comp.grid_columnconfigure(1, weight=1)
        titre(comp, "Composer l'affichage").grid(row=0, column=0, columnspan=2, sticky="w",
                                                 padx=2 * ESP, pady=(2 * ESP, ESP))

        def libelle(r: int, texte: str) -> None:
            ctk.CTkLabel(comp, text=texte, anchor="w", width=90
                         ).grid(row=r, column=0, sticky="w", padx=(2 * ESP, ESP), pady=ESP // 2)

        # un sélecteur par module : la palette choisie, dessinée comme sur le
        # tableau ; heure et minute aussi (on voit « 14. » avec son point)
        self.selecteurs: Dict[str, SelecteurPalette] = {}

        def selecteur(parent, cle: str, legende: bool = True) -> SelecteurPalette:
            sel = SelecteurPalette(parent, F.CHAMPS_PAR_CLE[cle], self.polices,
                                   self.ouvrir_liste, self._composition_changee, legende)
            self.selecteurs[cle] = sel
            return sel

        libelle(1, "Départ")
        fr_dep = ctk.CTkFrame(comp, fg_color="transparent")
        fr_dep.grid(row=1, column=1, sticky="w", padx=(0, 2 * ESP), pady=ESP // 2)
        selecteur(fr_dep, "heure", False).pack(side="left")
        selecteur(fr_dep, "minute", False).pack(side="left", padx=(ESP // 2, 0))
        bouton(fr_dep, "Maintenant", self._heure_actuelle, width=100
               ).pack(side="left", padx=(2 * ESP, 0))
        for i, cle in enumerate(["retard", "categorie", "via1", "remarque", "via2", "destination"], 2):
            libelle(i, F.CHAMPS_PAR_CLE[cle].libelle)
            selecteur(comp, cle).grid(row=i, column=1, sticky="w", padx=(0, 2 * ESP),
                                      pady=ESP // 2)
        self.var_adresse.trace_add("write", lambda *a: self.composer())

        comp.grid_rowconfigure(8, weight=1)       # boutons en bas de la carte
        self.lb_erreur = ctk.CTkLabel(comp, text="", text_color=ROUGE, wraplength=360,
                                      justify="left", anchor="w")
        self.lb_erreur.grid(row=9, column=0, columnspan=2, sticky="w", padx=2 * ESP)
        self.lb_erreur.grid_remove()
        self.bt_afficher = bouton(comp, "Envoyer au FLAPFLAP", self.afficher, principal=True,
                                  height=36, font=ctk.CTkFont(size=14, weight="bold"))
        self.bt_afficher.grid(row=10, column=0, columnspan=2, sticky="ew",
                              padx=2 * ESP, pady=(ESP, ESP))
        bts = ctk.CTkFrame(comp, fg_color="transparent")
        bts.grid(row=11, column=0, columnspan=2, sticky="ew", padx=2 * ESP, pady=(0, 2 * ESP))
        bts.grid_columnconfigure((0, 1), weight=1, uniform="bts")
        self.bt_effacer = bouton(bts, "Effacer l'affichage", self.effacer)
        self.bt_effacer.grid(row=0, column=0, sticky="ew", padx=(0, ESP // 2))
        self.bt_etat = bouton(bts, "Lire l'état du FLAPFLAP", self.lire_etat)
        self.bt_etat.grid(row=0, column=1, sticky="ew", padx=(ESP // 2, 0))

        ap = carte(vue)
        ap.grid(row=0, column=1, sticky="nsew")
        ap.grid_columnconfigure(0, weight=1)
        ap.grid_rowconfigure(1, weight=1)
        ap.grid_rowconfigure(2, weight=1)
        haut = ctk.CTkFrame(ap, fg_color="transparent")
        haut.grid(row=0, column=0, sticky="ew", padx=2 * ESP, pady=(2 * ESP, ESP))
        titre(haut, "Aperçu").pack(side="left")
        ctk.CTkLabel(haut, text=f"Voie {NUMERO_VOIE} (plaque fixe)", text_color=TEXTE_DISCRET
                     ).pack(side="right")
        self.apercu = ApercuTableau(ap, "À ENVOYER", self.polices)
        self.apercu.grid(row=1, column=0, sticky="nsew", padx=2 * ESP, pady=(0, ESP))
        self.relu = ApercuTableau(ap, "RELU SUR LE TABLEAU (R2)", self.polices)
        self.relu.grid(row=2, column=0, sticky="nsew", padx=2 * ESP, pady=(0, ESP))
        self.var_trame = tk.StringVar()
        self.var_hexa = tk.StringVar()
        for r, (nom, var) in enumerate((("Trame", self.var_trame), ("Hexa", self.var_hexa)), 3):
            fr = ctk.CTkFrame(ap, fg_color="transparent")
            fr.grid(row=r, column=0, sticky="ew", padx=2 * ESP,
                    pady=(0, 2 * ESP if r == 4 else ESP))
            fr.grid_columnconfigure(1, weight=1)
            ctk.CTkLabel(fr, text=nom, width=50, anchor="w", text_color=TEXTE_DISCRET
                         ).grid(row=0, column=0, sticky="w")
            ctk.CTkEntry(fr, textvariable=var, state="readonly", font=mono
                         ).grid(row=0, column=1, sticky="ew")

    def _construire_modules(self, tab, pad: dict, mono) -> None:
        """Vue de programmation, calquée sur les fenêtres de Palinc_Test
        (00, 01, 03, 04, 05 ; textes français de palinc_dico.txt), avec à droite
        la liste des modules et un essai de position."""
        tab.grid_columnconfigure(0, weight=7, uniform="modules")    # largeurs fixes
        tab.grid_columnconfigure(1, weight=3, uniform="modules")    # d'une page à l'autre
        tab.grid_rowconfigure(0, weight=1)
        police = ctk.CTkFont(size=15)
        self.police_palinc = police
        self.page_mod = 0
        self.calib_demarree = False      # fenêtre 03 : calibration lancée (CALB)
        self.calib_validee = False       # fenêtre 04 : palette enregistrée (WIN)

        # ---------------------------------------------------- fenêtre « Palinc »
        cadre = carte(tab)
        cadre.grid(row=0, column=0, sticky="nsew", padx=(0, 2 * ESP))
        cadre.grid_columnconfigure(0, weight=1)
        cadre.grid_rowconfigure(1, weight=1)
        self.lb_titre_palinc = ctk.CTkLabel(cadre, text="", fg_color=BARRE_PALINC,
                                            text_color=BLANC, anchor="w", corner_radius=6,
                                            font=ctk.CTkFont(size=13, weight="bold"))
        self.lb_titre_palinc.grid(row=0, column=0, sticky="ew", padx=ESP, pady=(ESP, 0),
                                  ipadx=ESP)
        corps = ctk.CTkFrame(cadre, fg_color="transparent")
        corps.grid(row=1, column=0, sticky="nsew", padx=10, pady=6)
        corps.grid_columnconfigure(0, weight=1)
        corps.grid_rowconfigure(0, weight=1)
        self.pages_mod: Dict[int, ctk.CTkFrame] = {}
        for n in (0, 1, 3, 4, 5):
            page = ctk.CTkFrame(corps, fg_color="transparent")
            page.grid(row=0, column=0, sticky="nsew")
            page.grid_columnconfigure(0, weight=1)
            self.pages_mod[n] = page

        def ligne(page, r, texte, **kw) -> ctk.CTkLabel:
            lb = ctk.CTkLabel(page, text=texte, font=police, anchor="w", justify="left", **kw)
            lb.grid(row=r, column=0, sticky="w", padx=4, pady=5)
            return lb

        def case(parent, var, largeur=70, **kw) -> ctk.CTkEntry:
            return ctk.CTkEntry(parent, textvariable=var, width=largeur, font=police, **kw)

        # --- Palinc Test 00 : démarrage
        p = self.pages_mod[0]
        p.grid_columnconfigure(0, weight=1)
        ctk.CTkLabel(p, text="PALINC TEST  -  version FlapFlap (bus direct)",
                     font=ctk.CTkFont(size=20)).grid(row=0, column=0, pady=(10, 14))
        f = ctk.CTkFrame(p)
        f.grid(row=1, column=0, pady=4)
        ctk.CTkLabel(f, text="Port COM :", font=police).pack(side="left", padx=(10, 4), pady=6)
        ctk.CTkLabel(f, textvariable=self.var_port, font=police, width=240, anchor="w"
                     ).pack(side="left", padx=(0, 10))
        ctk.CTkLabel(f, text="(Paramètres, bouton ☰)", text_color=TEXTE_DISCRET
                     ).pack(side="left", padx=(0, 10))
        f = ctk.CTkFrame(p)
        f.grid(row=2, column=0, pady=4)
        ctk.CTkLabel(f, text="Langue :  F (français)", font=police).pack(padx=10, pady=6)
        f = ctk.CTkFrame(p)
        f.grid(row=3, column=0, pady=4)
        ctk.CTkCheckBox(f, text="COTAPI", state="disabled", font=police).grid(row=0, column=0, padx=10, pady=6)
        for col, val in ((1, "020"), (3, "00")):
            e = ctk.CTkEntry(f, width=50, font=police)
            e.insert(0, val)
            e.configure(state="disabled")
            e.grid(row=0, column=col, padx=3)
        ctk.CTkButton(f, text="?", width=30, state="disabled").grid(row=0, column=2, padx=3)
        ctk.CTkLabel(f, text="Mux 00-15", font=police).grid(row=0, column=4, padx=(3, 10))
        ctk.CTkLabel(f, text="Via le COTAPI (020, Mux 00) : seulement avec Palinc_Test, ce "
                             "passage n'est pas documenté. Ici : « No Cotapi », 19200 bauds 8N2, "
                             "directement sur le bus des modules.",
                     wraplength=560, justify="left").grid(row=1, column=0, columnspan=5,
                                                          padx=10, pady=(0, 6))
        ctk.CTkLabel(p, text="Avant [Démarrer] : adaptateur USB-RS485 sur le bus des modules, "
                             "carte contrôleur retirée (détails : aide « ? » en bas à droite).",
                     text_color=TEXTE_DISCRET, wraplength=620, justify="left"
                     ).grid(row=4, column=0, pady=(2 * ESP, ESP))

        # --- Palinc Test 01 : identification et paramètres
        p = self.pages_mod[1]
        p.grid_columnconfigure(0, weight=0)      # textes à leur largeur naturelle
        p.grid_columnconfigure(2, weight=1)
        ligne(p, 0, "1. Connecter la palette")
        ligne(p, 1, "2. Introduire l'adresse actuelle de la palette")
        ligne(p, 2, "3. Cocher pour palette > 180 mm")
        ligne(p, 3, "4. Nombre de positions")
        ligne(p, 4, "5. Numéro de série")
        ligne(p, 5, "6. Adresse de la palette (de 0 à 255)")
        ligne(p, 6, "7. Mesure du courant ( < 12 mA )")
        ligne(p, 7, "8. Presser sur [Suivant]")
        self.var_adr_mod = tk.StringVar(value="0")
        self.var_grand = tk.BooleanVar(value=True)
        self.var_nb_pos = tk.StringVar(value="62")
        self.var_serie = tk.StringVar(value="")
        self.var_nouv_adr = tk.StringVar(value="0")
        self.var_i_repos = tk.StringVar(value=COURANT_REPOS)
        self.var_i_rot = tk.StringVar(value=COURANT_ROTATION[True])
        ctk.CTkCheckBox(p, text="", variable=self.var_grand, width=24
                        ).grid(row=2, column=1, sticky="w", padx=4)
        fr = ctk.CTkFrame(p, fg_color="transparent")
        fr.grid(row=3, column=1, columnspan=2, sticky="w")
        for v in NB_POSITIONS:
            ctk.CTkRadioButton(fr, text=v, value=v, variable=self.var_nb_pos, width=42,
                               radiobutton_width=16, radiobutton_height=16).pack(side="left")
        self.lb_type_code = ctk.CTkLabel(fr, text="", text_color=TEXTE_DISCRET, width=50, anchor="w")
        self.lb_type_code.pack(side="left", padx=(6, 0))
        e = case(p, self.var_serie, 150, state="readonly")
        e.grid(row=4, column=1, columnspan=2, sticky="w", padx=4)
        case(p, self.var_nouv_adr, 60, justify="center").grid(row=5, column=1, sticky="w", padx=4)
        case(p, self.var_i_repos, 60).grid(row=6, column=1, sticky="w", padx=4)
        ctk.CTkLabel(p, text="ampèremètre sur le 30 V", text_color=TEXTE_DISCRET
                     ).grid(row=6, column=2, columnspan=2, sticky="w", padx=4)
        # colonne de droite : adresse actuelle et boutons
        droite = ctk.CTkFrame(p, fg_color="transparent")
        droite.grid(row=0, column=3, rowspan=5, sticky="ne", padx=(10, 0))
        self.bt_chercher_mod = ctk.CTkButton(droite, text="Rechercher adresse", width=150,
                                             command=self.chercher_modules)
        self.bt_chercher_mod.pack(pady=(4, 2))
        self.lb_progres_mod = ctk.CTkLabel(droite, text="", height=16)
        self.lb_progres_mod.pack()
        case(droite, self.var_adr_mod, 60, justify="center").pack(pady=2)
        self.bt_lire_mod = ctk.CTkButton(droite, text="?", width=60, command=self.lire_module)
        self.bt_lire_mod.pack(pady=2)
        self.bt_pas = ctk.CTkButton(droite, text="Step", width=60,
                                    command=lambda: self.action_module("pas"))
        self.bt_pas.pack(pady=2)

        # --- Palinc Test 03 : rotation et début de calibration
        p = self.pages_mod[3]
        ligne(p, 0, "1. Mesure du courant lorsque la palette tourne ( mA )")
        self.lb_limite_rot = ctk.CTkLabel(p, text="", font=police)
        self.lb_limite_rot.grid(row=0, column=1, sticky="w", padx=8)
        self.bt_tourner = ctk.CTkButton(p, text="Tourner", width=200, height=34, font=police,
                                        command=self.tourner)
        self.bt_tourner.grid(row=1, column=0, pady=4)
        case(p, self.var_i_rot, 70).grid(row=1, column=1, sticky="w", padx=8)
        ligne(p, 2, "2. Presser sur [Suivant] pour la calibration")
        # étapes 3 et 4 : affichées une fois la calibration lancée
        self.bt_step = ctk.CTkButton(p, text="STEP", width=90, height=34, font=police,
                                     command=lambda: self.action_module("pas"))
        self.bt_step.grid(row=3, column=1, sticky="w", padx=8)
        self.suite3 = [ligne(p, 3, "3. Presser [STEP] jusqu'à une position sérigraphiée"),
                       self.bt_step, ligne(p, 4, "4. Presser sur [Suivant]")]

        # --- Palinc Test 04 : calibration
        p = self.pages_mod[4]
        self.var_pulses1 = tk.IntVar(value=0)
        self.var_pulses2 = tk.IntVar(value=0)
        self.var_pos_calib = tk.StringVar(value="0")
        ligne(p, 0, "1. Presser [PULSE] pour qu'un feuillet tombe")
        fr = ctk.CTkFrame(p, fg_color="transparent")
        fr.grid(row=0, column=1, sticky="w", padx=8)
        self.bt_impulsion = ctk.CTkButton(fr, text="PULSE", width=90, height=34, font=police,
                                          command=lambda: self.pulse(1))
        self.bt_impulsion.pack(side="left")
        ctk.CTkLabel(fr, textvariable=self.var_pulses1, width=30).pack(side="left", padx=6)
        ligne(p, 1, "2. Noter la position selon liste de sérigraphie")
        fr = ctk.CTkFrame(p, fg_color="transparent")
        fr.grid(row=1, column=1, sticky="w", padx=8)
        case(fr, self.var_pos_calib, 50, justify="center").pack(side="left")
        self.lb_texte_calib = ctk.CTkLabel(fr, text="", text_color=("#2d327d", "#9fa8ff"))
        self.lb_texte_calib.pack(side="left", padx=6)
        ligne(p, 2, "3. Presser [Suivant] (doit se mettre en pos. 0)")
        # étapes 4 à 7 : affichées après [Suivant] (palette enregistrée)
        self.suite4 = [ligne(p, 3, "4. Presser [PULSE] pour qu'un feuillet tombe")]
        fr = ctk.CTkFrame(p, fg_color="transparent")
        fr.grid(row=3, column=1, sticky="w", padx=8)
        self.suite4.append(fr)
        self.bt_pulse2 = ctk.CTkButton(fr, text="PULSE", width=90, height=34, font=police,
                                       command=lambda: self.pulse(2))
        self.bt_pulse2.pack(side="left")
        self.lb_pulses2 = ctk.CTkLabel(fr, textvariable=self.var_pulses2, width=30,
                                       font=ctk.CTkFont(size=15, weight="bold"))
        self.lb_pulses2.pack(side="left", padx=6)
        self.lb_limites = ctk.CTkLabel(fr, text="")
        self.lb_limites.pack(side="left", padx=4)
        lb5 = ligne(p, 4, "5. Si PULSE hors limites, presser [Précédent] pour recalibrer")
        lb5.grid_configure(columnspan=2)
        self.lb_etiquette = ctk.CTkLabel(p, text="", width=60, fg_color=JAUNE_ETIQUETTE,
                                         text_color=NOIR, font=police, corner_radius=0)
        self.lb_etiquette.grid(row=5, column=1, sticky="w", padx=8)
        self.suite4 += [lb5, ligne(p, 5, "6. Écrire l'adresse sur l'étiquette"),
                        self.lb_etiquette, ligne(p, 6, "7. Calibration terminée")]

        # --- Palinc Test 05 : protocole
        p = self.pages_mod[5]
        ligne(p, 0, "1. Protocole")
        self.vars_protocole: Dict[str, tk.StringVar] = {}
        for r, (cle, libelle) in enumerate(CHAMPS_PROTOCOLE, 1):
            ctk.CTkLabel(p, text=libelle, font=police, anchor="w"
                         ).grid(row=r, column=0, sticky="w", padx=4, pady=3)
            var = tk.StringVar(value="")
            case(p, var, 140).grid(row=r, column=1, sticky="w", padx=8, pady=3)
            self.vars_protocole[cle] = var
        r = len(CHAMPS_PROTOCOLE) + 1
        ctk.CTkLabel(p, text="Remarque", font=police, anchor="w"
                     ).grid(row=r, column=0, sticky="w", padx=4, pady=3)
        self.var_remarque = tk.StringVar(value=REMARQUES_PROTOCOLE[0])
        ctk.CTkComboBox(p, variable=self.var_remarque, values=REMARQUES_PROTOCOLE, width=300,
                        state="readonly").grid(row=r, column=1, sticky="w", padx=8, pady=3)
        ctk.CTkLabel(p, text=f"« Protocoler » ajoute une ligne à {os.path.basename(FICHIER_PROTOCOLE)} "
                             f"(même format que Palinc_Test), dans le dossier du programme.",
                     text_color=TEXTE_DISCRET, wraplength=560, justify="left"
                     ).grid(row=r + 1, column=0, columnspan=2, sticky="w", padx=4, pady=(8, 0))

        # --- message (« La palette ne répond pas »...) et boutons du bas
        self.lb_msg_palinc = ctk.CTkLabel(cadre, text="", text_color=ROUGE, font=police,
                                          wraplength=640, justify="left")
        self.lb_msg_palinc.grid(row=2, column=0, sticky="w", padx=14)
        bas = ctk.CTkFrame(cadre, fg_color="transparent")
        bas.grid(row=3, column=0, sticky="ew", padx=10, pady=(4, 10))
        for c in range(3):
            bas.grid_columnconfigure(c, weight=1, uniform="nav")
        gras = ctk.CTkFont(size=14, weight="bold")
        self.bt_precedent = ctk.CTkButton(bas, text="Précédent", font=gras, command=self.precedent)
        self.bt_suivant = ctk.CTkButton(bas, text="Suivant", font=gras, command=self.suivant)
        self.bt_redemarrer = ctk.CTkButton(bas, text="Redémarrer", font=gras,
                                           command=self.redemarrer)
        self.bt_demarrer = ctk.CTkButton(bas, text="Démarrer", font=gras, command=self.demarrer)
        self.bt_protocoler = ctk.CTkButton(bas, text="Protocoler", font=gras,
                                           command=lambda: self.protocoler(True))
        self.bt_sans_protocole = ctk.CTkButton(bas, text="Ne PAS protocoler", font=gras,
                                               command=lambda: self.protocoler(False))
        self.places_nav = {self.bt_precedent: 0, self.bt_suivant: 1, self.bt_redemarrer: 2,
                           self.bt_demarrer: 2, self.bt_protocoler: 0, self.bt_sans_protocole: 2}
        for b, c in self.places_nav.items():
            b.grid(row=0, column=c, padx=8, sticky="ew")
            b.grid_remove()

        # ------------------------------------------------ colonne de droite
        cote = carte(tab)
        cote.grid(row=0, column=1, sticky="nsew")
        cote.grid_columnconfigure(0, weight=1)
        cote.grid_rowconfigure(3, weight=1)
        ctk.CTkLabel(cote, text="Module du tableau de Sierre", font=ctk.CTkFont(weight="bold")
                     ).grid(row=0, column=0, sticky="w", **pad)
        fr = ctk.CTkFrame(cote, fg_color="transparent")
        fr.grid(row=1, column=0, sticky="ew", **pad)
        self.var_champ_mod = tk.StringVar(value="(aucun)")
        ctk.CTkOptionMenu(fr, variable=self.var_champ_mod, width=140, **STYLE_MENU,
                          values=["(aucun)"] + [c.libelle for c in F.CHAMPS],
                          command=lambda v: self._choisir_module_sierre()).pack(side="left")
        self.lb_module_sierre = ctk.CTkLabel(fr, text="", text_color=TEXTE_DISCRET, justify="left")
        self.lb_module_sierre.pack(side="left", padx=8)
        ctk.CTkLabel(cote, text="Modules trouvés (« Rechercher adresse »)",
                     font=ctk.CTkFont(weight="bold")).grid(row=2, column=0, sticky="w", **pad)
        self._styler_arbre()
        self.arbre = ttk.Treeview(cote, columns=("adr", "type", "pos"), show="headings",
                                  height=6, selectmode="browse", style="Modules.Treeview")
        for col, titre, larg in (("adr", "Adresse", 70), ("type", "Type", 130),
                                 ("pos", "Position", 70)):
            self.arbre.heading(col, text=titre)
            self.arbre.column(col, width=larg, anchor="center")
        self.arbre.grid(row=3, column=0, sticky="nsew", **pad)
        self.arbre.bind("<<TreeviewSelect>>", self._selection_module)
        self.lb_info_mod = ctk.CTkLabel(cote, text="—", font=mono, anchor="w", justify="left",
                                        wraplength=420)
        self.lb_info_mod.grid(row=4, column=0, sticky="w", **pad)
        ctk.CTkLabel(cote, text="Essai : aller à une position", font=ctk.CTkFont(weight="bold")
                     ).grid(row=5, column=0, sticky="w", padx=2 * ESP, pady=(2 * ESP, ESP // 2))
        fr = ctk.CTkFrame(cote, fg_color="transparent")
        fr.grid(row=6, column=0, sticky="w", **pad)
        self.var_pos_mod = tk.StringVar(value="0")
        ChampNombre(fr, self.var_pos_mod, 0, 79).pack(side="left")
        self.bt_aller = ctk.CTkButton(fr, text="Aller", width=70, command=self.aller_module)
        self.bt_aller.pack(side="left", padx=4)
        self.bt_zero = ctk.CTkButton(fr, text="Zéro", width=70,
                                     command=lambda: self.action_module("zero"))
        self.bt_zero.pack(side="left", padx=4)
        self.lb_texte_pos = ctk.CTkLabel(cote, text="", text_color=("#2d327d", "#9fa8ff"))
        self.lb_texte_pos.grid(row=7, column=0, sticky="w", padx=2 * ESP, pady=(0, 2 * ESP))

        for v in (self.var_pos_mod, self.var_pos_calib):
            v.trace_add("write", lambda *a: self._maj_texte_position())
        self.var_nb_pos.trace_add("write", lambda *a: self._maj_limites())
        self.var_grand.trace_add("write", lambda *a: self._changer_grand())
        # la case 6 (nouvelle adresse) suit l'adresse actuelle : pas de renumérotation
        # involontaire au [Suivant]
        self.var_adr_mod.trace_add("write", lambda *a: (
            self.var_nouv_adr.set(self.var_adr_mod.get()), self._maj_limites()))
        self.var_pulses2.trace_add("write", lambda *a: self._maj_limites())

        self.boutons_modules = [self.bt_chercher_mod, self.bt_lire_mod, self.bt_pas,
                                self.bt_tourner, self.bt_step, self.bt_impulsion, self.bt_pulse2,
                                self.bt_aller, self.bt_zero]
        self.boutons_nav = list(self.places_nav)
        self._maj_limites()
        self._aller_page(0)

    # ============================================================ utilitaires
    def _changer_theme(self, libelle: str) -> None:
        ctk.set_appearance_mode(THEMES.get(libelle, "system"))
        self._styler_arbre()
        self._couleurs_journal()

    def _sombre(self) -> bool:
        return ctk.get_appearance_mode() == "Dark"

    def _couleurs_journal(self) -> None:
        i = 1 if self._sombre() else 0
        for tag, couleurs in COULEURS_JOURNAL.items():
            self.journal_txt.tag_config(tag, foreground=couleurs[i])

    def _styler_arbre(self) -> None:
        """La liste des modules (ttk.Treeview) suit le thème clair / sombre."""
        style = ttk.Style(self)
        style.theme_use("clam")
        sombre = self._sombre()
        fond, texte, entete = (("#292929", "#e6e6e6", "#333333") if sombre
                               else ("#ffffff", "#1a1a1a", "#ececec"))
        style.configure("Modules.Treeview", rowheight=24, background=fond,
                        fieldbackground=fond, foreground=texte, borderwidth=0)
        style.configure("Modules.Treeview.Heading", background=entete, foreground=texte,
                        relief="flat")
        style.map("Modules.Treeview", background=[("selected", ACCENT[1 if sombre else 0])],
                  foreground=[("selected", "#ffffff")])

    def log(self, texte: str, tag: Optional[str] = None) -> None:
        """Ajoute une ligne au journal (thread de l'interface) ; la barre d'état
        montre la dernière (sauf le détail des octets)."""
        self.journal_txt.configure(state="normal")
        for ligne in texte.splitlines() or [""]:
            self.journal_txt.insert("end", f"{time.strftime('%H:%M:%S')}  {ligne}\n", tag)
        self.journal_txt.see("end")
        self.journal_txt.configure(state="disabled")
        if tag != "octets":
            self.statut((texte.splitlines() or [""])[0].strip(), tag)

    def log_fil(self, texte: str, tag: Optional[str] = None) -> None:
        """Version sûre depuis un thread de travail."""
        self.file_ui.put(lambda: self.log(texte, tag))

    def statut(self, texte: str, niveau: Optional[str] = None) -> None:
        """Message de la barre d'état (une ligne)."""
        couleur = {"erreur": ROUGE, "alerte": ORANGE, "ok": VERT}.get(niveau, TEXTE_DISCRET)
        t = texte if len(texte) <= 140 else texte[:139] + "…"
        self.lb_statut.configure(text=t, text_color=couleur)

    def confirmer(self, titre: str, message: str) -> bool:
        return messagebox.askyesno(titre, message, parent=self)

    def _vider_journal(self) -> None:
        self.journal_txt.configure(state="normal")
        self.journal_txt.delete("1.0", "end")
        self.journal_txt.configure(state="disabled")

    def basculer_journal(self, ouvrir: Optional[bool] = None) -> None:
        self.journal_ouvert = (not self.journal_ouvert) if ouvrir is None else bool(ouvrir)
        if self.journal_ouvert:
            # la zone des vues garde sa hauteur utile (rien n'est coupé, même à
            # 1100×700) ; le journal prend la hauteur qui reste
            self.update_idletasks()
            marges = self.zone.winfo_reqheight() - self.vues[self.vue].winfo_reqheight()
            utile = max(v.winfo_reqheight() for v in self.vues.values()) + marges
            self.grid_rowconfigure(1, weight=10, minsize=utile)
            self.cadre_journal.grid(row=2, column=0, sticky="nsew")
        else:
            self.cadre_journal.grid_remove()
        self.bt_journal.configure(text="▾ Journal" if self.journal_ouvert else "▸ Journal")
        if self.id_file is not None:              # après le démarrage : à enregistrer
            self._planifier_sauvegarde()

    def _vider_file_ui(self) -> None:
        try:
            while True:
                self.file_ui.get_nowait()()
        except queue.Empty:
            pass
        self.id_file = self.after(50, self._vider_file_ui)

    # -- calques (panneau Paramètres, menu Vue, aide, listes de palettes)
    def _echelle_dpi(self) -> float:
        """Facteur d'échelle de CustomTkinter : place() multiplie x et y par ce facteur."""
        return ctk.ScalingTracker.get_widget_scaling(self)

    def _ouvrir_calque(self, cadre, declencheur, placer: Callable[[], None]) -> None:
        self._fermer_calque()
        self.calque, self.calque_declencheur = cadre, declencheur
        placer()
        cadre.lift()

    def _fermer_calque(self) -> None:
        cadre, self.calque, self.calque_declencheur = self.calque, None, None
        if cadre is not None:
            cadre.place_forget()
            fermeture = getattr(cadre, "a_la_fermeture", None)
            if fermeture:
                fermeture()

    @staticmethod
    def _dans(widget, zone) -> bool:
        """widget est zone ou l'un de ses descendants (chemins Tk)."""
        chemin, z = str(widget), str(zone)
        return chemin == z or chemin.startswith(z + ".")

    def _clic_global(self, evt) -> None:
        """Un clic hors du calque ouvert (et hors de son bouton) le ferme."""
        if self.calque is None:
            return
        for zone in (self.calque, self.calque_declencheur):
            if zone is not None and self._dans(evt.widget, zone):
                return
        self._fermer_calque()

    def _molette(self, evt, delta: Optional[float] = None) -> None:
        """Molette sur la liste de palettes ouverte, où que soit le pointeur dans
        la liste (palettes, recherche, marges). Sous Tk 8.6, le pavé tactile
        arrive aussi ici (Windows cumule les petits pas jusqu'à un cran)."""
        liste = self.liste_palettes
        if self.calque is not liste or not self._dans(evt.widget, liste):
            return
        if self._dans(evt.widget, liste.barre):
            return                       # la barre de défilement gère sa molette
        if delta is None:                # macOS : delta en lignes, pas en 1/120 de cran
            delta = evt.delta * (40 if sys.platform == "darwin" else 1)
        liste.defiler(delta)

    def _molette_fine(self, evt) -> None:
        """<TouchpadScroll> (Tk 9) : pavé tactile et souris à défilement fin, que
        Tk 9 n'envoie plus en <MouseWheel>."""
        liste = self.liste_palettes
        if self.calque is not liste or not self._dans(evt.widget, liste):
            return
        _, dy = self.tk.splitlist(self.tk.call("tk::PreciseScrollDeltas", evt.delta))
        liste.defiler(float(dy))

    def _placer_sous(self, cadre, widget, decalage: int = ESP // 2) -> None:
        """Pose un calque sous un widget (coordonnées logiques de CustomTkinter)."""
        s = self._echelle_dpi()
        x = (widget.winfo_rootx() - self.winfo_rootx()) / s
        y = (widget.winfo_rooty() - self.winfo_rooty() + widget.winfo_height()) / s + decalage
        cadre.place(x=x, y=y)

    def basculer_parametres(self) -> None:
        if self.calque is self.panneau:
            self._fermer_calque()
        else:
            self._ouvrir_calque(self.panneau, self.bt_menu,
                                lambda: self.panneau.place(in_=self.zone, x=0, y=0, relheight=1.0))

    def basculer_menu_vues(self) -> None:
        if self.calque is self.menu_vues:
            self._fermer_calque()
            return
        for cle, b in self.entrees_vues.items():
            actuelle = cle == self.vue
            b.configure(text_color=ACCENT if actuelle else TEXTE,
                        font=ctk.CTkFont(weight="bold" if actuelle else "normal"))
        self._ouvrir_calque(self.menu_vues, self.bt_vue,
                            lambda: self._placer_sous(self.menu_vues, self.bt_vue))

    def basculer_aide(self) -> None:
        if self.calque is self.aide:
            self._fermer_calque()
            return
        titre_aide, texte = AIDE[self.vue]
        self.lb_aide_titre.configure(text=titre_aide)
        self.lb_aide.configure(text=texte)
        s = self._echelle_dpi()
        self._ouvrir_calque(self.aide, self.bt_aide, lambda: self.aide.place(
            relx=1.0, rely=1.0, anchor="se", x=-2 * ESP,
            y=-(self.barre.winfo_height() / s + ESP)))

    # -- vues
    def montrer_vue(self, cle: str) -> None:
        """Affiche une vue (un seul cadre visible : pas de CTkTabview). Hors
        connexion, la liaison série prend les réglages de la vue : 9600 7E1
        (tableau) ou 19200 8N2 (bus des modules)."""
        self.vue = cle
        for c, cadre in self.vues.items():
            (cadre.grid if c == cle else cadre.grid_remove)()
        self.bt_vue.configure(text=f"Vue : {VUES[cle]}   ▾")
        if self.lien is None:
            self._appliquer_profil()
        self._maj_etat_boutons()

    def cible(self) -> str:
        """Cible de la vue affichée (tableau ou bus des modules)."""
        return CIBLE_PAR_VUE[self.vue]

    def _appliquer_profil(self) -> None:
        baud, fmt = PROFILS[self.cible()]
        self.var_baud.set(baud)
        self.var_format.set(fmt)

    def _maj_resume(self) -> None:
        """Résumé de la liaison, à droite de la barre d'état."""
        cible = self.cible_connectee or self.cible()
        parties = [self._port_choisi() or "aucun port",
                   f"{self.var_baud.get()} {self.var_format.get()}"]
        if cible == CIBLE_TABLEAU:
            try:
                adresse = f"adresse {int(self.var_adresse.get()):03d}"
            except ValueError:
                adresse = "adresse ?"
            parties += [self.var_liaison.get(), adresse]
        else:
            parties.append("bus des modules (RS485)")
        self.lb_resume.configure(text="  ·  ".join(parties))

    def ouvrir_liste(self, sel: SelecteurPalette, texte: str = "") -> None:
        """Ouvre la liste des palettes d'un champ sous son bouton (au-dessus
        s'il n'y a pas la place) ; un 2e clic sur le bouton la referme."""
        liste = self.liste_palettes
        if self.calque is liste and liste.selecteur is sel and not texte:
            self._fermer_calque()
            return
        self._fermer_calque()
        s = self._echelle_dpi()
        bas_fenetre = (self.winfo_height() - self.barre.winfo_height()) / s - ESP
        haut_fenetre = self.entete.winfo_height() / s + ESP // 2     # sous l'en-tête
        y_sel = (sel.winfo_rooty() - self.winfo_rooty()) / s
        h_sel = sel.winfo_height() / s
        dessous = bas_fenetre - (y_sel + h_sel + ESP // 2)
        dessus = y_sel - ESP // 2 - haut_fenetre
        lignes = int((max(dessous, dessus) - ENTETE_LISTE) // HAUT_LIGNE_LISTE)
        largeur, hauteur = liste.preparer(sel, texte, max(3, min(LIGNES_LISTE_MAX, lignes)))
        y = (y_sel + h_sel + ESP // 2 if hauteur <= dessous
             else max(haut_fenetre, y_sel - ESP // 2 - hauteur))
        x = min((sel.winfo_rootx() - self.winfo_rootx()) / s, self.winfo_width() / s - largeur - ESP)
        self._ouvrir_calque(liste, sel, lambda: liste.place(x=x, y=y))
        liste.recherche.focus_set()

    def _heure_actuelle(self) -> None:
        t = time.localtime()
        for cle, valeur in (("heure", str(t.tm_hour)), ("minute", str(t.tm_min))):
            self.selecteurs[cle].choisir(F.resoudre_valeur(F.CHAMPS_PAR_CLE[cle], valeur))

    def _rafraichir_ports(self) -> None:
        """Liste les ports ; garde le port choisi (ou enregistré) s'il est
        présent, sinon prend le premier et le signale."""
        try:
            ports = F.lister_ports()
        except RuntimeError as e:
            self.log(str(e), "erreur")
            return
        libelles = {dev: f"{dev} - {desc}" for dev, desc in ports}
        self.cb_port.configure(values=list(libelles.values()))
        voulu = self._port_choisi()
        if voulu in libelles:
            self.var_port.set(libelles[voulu])
        elif ports:
            self.var_port.set(libelles[ports[0][0]])
            if voulu:
                self.log(f"Port {voulu} absent : {ports[0][0]} choisi.", "alerte")
        if not ports:
            self.log("Aucun port série détecté. Branche l'adaptateur USB puis clique ↻ "
                     "(Paramètres).", "alerte")

    def _port_choisi(self) -> str:
        return self.var_port.get().split(" - ", 1)[0].strip()

    def _adresse(self) -> int:
        a = int(self.var_adresse.get())
        F.verifier_adresse(a)
        return a

    def _adr_module(self) -> int:
        a = int(self.var_adr_mod.get())
        if not 0 <= a <= 255:
            raise ValueError(f"adresse de module {a} hors plage 0-255")
        return a

    def _delai_verif(self) -> int:
        """Délai avant la vérification (Paramètres), ramené dans 12-60 s."""
        return self.ch_delai.normaliser()

    def _attendre(self, secondes: float) -> None:
        """(thread de travail) Attente avant la vérification ; remplacée dans les tests."""
        time.sleep(secondes)

    def envoi_seul(self) -> bool:
        return self.var_liaison.get() == LIAISON_ENVOI

    def _changer_liaison(self) -> None:
        if self.envoi_seul():
            self.relu.mettre_a_jour(None, "RELU : indisponible en « envoi seul »")
        else:
            self.relu.mettre_a_jour(None, "RELU SUR LE TABLEAU (R2) - « Lire l'état du "
                                          "FLAPFLAP » pour actualiser")
        self._planifier_maintien()
        self._maj_etat_boutons()

    def _maj_etat_boutons(self) -> None:
        connecte = self.lien is not None
        tableau = connecte and self.cible_connectee == CIBLE_TABLEAU
        modules = connecte and self.cible_connectee == CIBLE_MODULES
        libre = not self.occupe
        etat = lambda ok: "normal" if ok else "disabled"  # noqa: E731
        for b in (self.bt_afficher, self.bt_effacer, self.bt_etat, self.bt_reinit):
            self._activer(b, tableau and libre)
        self.ck_verifier.configure(state=etat(not self.envoi_seul()))
        self.ch_delai.configure_etat(etat(not self.envoi_seul()))
        self._activer(self.bt_chercher, tableau and not self.envoi_seul()
                      and (libre or self.recherche_en_cours == "tableau"))
        self.bt_chercher.configure(text="Arrêter" if self.recherche_en_cours == "tableau"
                                   else "Chercher l'adresse du tableau")
        for b in self.boutons_modules:
            self._activer(b, modules and libre)
        for b in self.boutons_nav:
            self._activer(b, libre)
        if modules and self.recherche_en_cours == "modules":
            self._activer(self.bt_chercher_mod, True)
            self.bt_chercher_mod.configure(text="Arrêter")
        else:
            self.bt_chercher_mod.configure(text="Rechercher adresse")
        self.bt_connecter.configure(text="Déconnecter" if connecte else "Connecter")
        self._activer(self.bt_connecter, libre)
        for w in (self.cb_port, self.bt_ports, self.om_baud, self.om_format, self.ck_rts):
            w.configure(state=etat(not connecte))
        for rb in self.rb_liaison:
            rb.configure(state=etat(self.vue == VUE_AFFICHAGE))
        if connecte:
            self.lb_etat.configure(text=f"● connecté ({self.lien.ser.port})", text_color=VERT)
        else:
            self.lb_etat.configure(text="● déconnecté", text_color=ROUGE)
        self._maj_resume()

    @staticmethod
    def _activer(w, actif: bool) -> None:
        """Active ou grise un widget ; un bouton plein (accent) passe en gris,
        sinon il aurait l'air actif."""
        w.configure(state="normal" if actif else "disabled")
        if isinstance(w, ctk.CTkButton) and w.cget("fg_color") != "transparent":
            if not hasattr(w, "fond_actif"):
                w.fond_actif = w.cget("fg_color")
            w.configure(fg_color=w.fond_actif if actif else FOND_DESACTIVE)

    def _maj_detail(self) -> None:
        if self.lien is not None:
            self.lien.verbeux = self.var_detail.get()

    def _montrer_alertes(self, alertes: List[str]) -> None:
        """Alertes du tableau (S0, S1...) : en rouge dans la barre d'état,
        texte complet dans le journal (clic sur l'alerte : ouvre le journal)."""
        if alertes:
            plus = f" (+{len(alertes) - 1})" if len(alertes) > 1 else ""
            self.lb_alerte.configure(text=f"Alerte : {resume_alerte(alertes[0])}{plus}")
            self.lb_alerte.grid()
            self.lb_statut.grid_remove()          # l'alerte prime sur le dernier message
        else:
            self.lb_alerte.configure(text="")
            self.lb_alerte.grid_remove()
            self.lb_statut.grid()

    # ========================================================= composition
    def _composition_changee(self) -> None:
        self.composer()
        self._planifier_sauvegarde()

    def lire_positions(self) -> List[int]:
        """Positions choisies dans les sélecteurs, dans l'ordre du message."""
        return [self.selecteurs[c.cle].position for c in F.CHAMPS]

    def composer(self) -> Optional[bytes]:
        """Met à jour l'aperçu et le message ; retourne la trame ou None."""
        try:
            positions = self.lire_positions()
            face = F.codes_face(positions)
            trame = F.message_affichage(self._adresse(), [face])     # une seule face
        except ValueError as e:
            self.lb_erreur.configure(text=str(e))
            self.lb_erreur.grid()
            self.var_trame.set("")
            self.var_hexa.set("")
            return None
        self.lb_erreur.configure(text="")
        self.lb_erreur.grid_remove()
        self.apercu.mettre_a_jour({c.cle: p for c, p in zip(F.CHAMPS, positions)})
        self.var_trame.set(F.lisible(trame))
        self.var_hexa.set(F.hexa(trame))
        return trame

    # ======================================================== tâches série
    def _lancer(self, nom: str, travail: Callable[[], None]) -> None:
        """Exécute une opération série dans un thread, une à la fois."""
        if self.occupe:
            self.log("Une opération est déjà en cours.", "alerte")
            return
        self.occupe = True
        self._maj_etat_boutons()

        def fil():
            try:
                with self.verrou:
                    travail()
            except Exception as e:  # erreur matérielle (USB débranché...) : affichée
                self.log_fil(f"{nom} : erreur {type(e).__name__} : {e}", "erreur")
                if isinstance(e, OSError):  # SerialException hérite d'OSError
                    self.file_ui.put(self._perte_liaison)
            finally:
                self.file_ui.put(self._fin_tache)

        threading.Thread(target=fil, daemon=True).start()

    def _fin_tache(self) -> None:
        self.occupe = False
        self.recherche_en_cours = None
        self._maj_etat_boutons()

    def _perte_liaison(self) -> None:
        if self.lien is not None:
            try:
                self.lien.fermer()
            except OSError:
                pass
            self.lien = None
            self.cible_connectee = None
            self._annuler_maintien()
            self._appliquer_profil()
            self.log("Liaison série perdue : reconnecte-toi.", "erreur")
            self._maj_etat_boutons()

    def _journal_reponses(self, questions: List[str], reponses: List[str]) -> None:
        for ligne in F.formater_reponses(questions, reponses):
            # « ! » en tête de ligne : ailleurs, c'est le code de la palette 0
            tag = "alerte" if (ligne.lstrip().startswith("!") or "IGNORÉ" in ligne
                               or "erreur" in ligne.lower()) else None
            self.log_fil(ligne, tag)
        alertes = F.alertes_etat(questions, reponses)
        for a in alertes:
            self.log_fil("Alerte : " + a, "erreur")
        self.file_ui.put(lambda: self._montrer_alertes(alertes))

    def _relu_depuis_r2(self, questions: List[str], reponses: List[str]) -> None:
        if "R2" not in questions:
            return
        i = questions.index("R2")
        if i >= len(reponses):
            return
        ligne = F.ligne_relue(reponses[i], "R2")
        positions = positions_depuis_codes(ligne) if ligne else None
        self.file_ui.put(lambda: self.relu.mettre_a_jour(positions))

    def _questionner(self, adresse: int, questions: str):
        _, reps, brut = self.lien.questionner(adresse, questions)
        if not brut:
            self.log_fil(f"Pas de réponse de l'adresse {adresse:03d}. Vérifier adresse, "
                         f"vitesse/format, câblage (voie de retour).", "erreur")
            return None
        q = F.decouper_questions(questions)
        self._journal_reponses(q, reps)
        self._relu_depuis_r2(q, reps)
        return reps

    # ===================================================== connexion
    def basculer_connexion(self) -> None:
        if self.lien is not None:
            if self.occupe:
                self.arret_recherche.set()
                self.log("Opération en cours : attends qu'elle se termine.", "alerte")
                return
            self._annuler_maintien()
            with self.verrou:
                self.lien.fermer()
            self.lien = None
            self.cible_connectee = None
            self._appliquer_profil()             # réglages de la vue affichée
            self.log("Déconnecté.")
            self._maj_etat_boutons()
            return
        port = self._port_choisi()
        if not port:
            self.log("Choisis un port série.", "erreur")
            return
        cible = self.cible()
        journal = lambda t: self.log_fil(t, "octets")  # noqa: E731
        try:
            if cible == CIBLE_TABLEAU:
                self.lien = F.Liaison(port, int(self.var_baud.get()), self.var_format.get(),
                                      timeout=1.0, verbeux=self.var_detail.get(),
                                      journal=journal, rts_emission=self.var_rts.get())
            else:
                self.lien = M.BusModules(port, int(self.var_baud.get()), self.var_format.get(),
                                         verbeux=self.var_detail.get(), journal=journal,
                                         rts_emission=self.var_rts.get())
        except Exception as e:  # port occupé, inexistant, pyserial absent...
            self.lien = None
            self.log(f"Impossible d'ouvrir {port} : {e}", "erreur")
            self._maj_etat_boutons()
            return
        self.cible_connectee = cible
        self.log(f"Port {port} ouvert ({self.var_baud.get()} bauds, {self.var_format.get()}) "
                 f"- cible : {cible}.", "ok")
        self._maj_etat_boutons()
        if cible == CIBLE_MODULES:
            self.log("Mode modules : le contrôleur COTAP-I doit être retiré du bus.", "alerte")
            return
        if self.envoi_seul():
            self.log("Liaison « envoi seul » : aucune question n'est envoyée au tableau.")
            return
        try:
            adresse = self._adresse()
        except ValueError as e:
            self.log(str(e), "erreur")
            return
        self._lancer("Connexion", lambda: self._questionner(adresse, "M2S0S1S3S4R4"))
        self._planifier_maintien()

    # ===================================================== actions tableau
    def afficher(self) -> None:
        trame = self.composer()
        if trame is None:
            self.log("Affichage impossible : " + self.lb_erreur.cget("text"), "erreur")
            return
        adresse = self._adresse()
        envoi_seul = self.envoi_seul()
        verifier = self.var_verifier.get() and not envoi_seul
        delai = self._delai_verif()

        def travail():
            if not envoi_seul:
                reps = self._questionner(adresse, "M2S0S1")
                if reps:
                    c = F.caractere_status(reps[0], "S0")
                    if c and F._bits(c) & 0x04:
                        self.log_fil("Le texte va être ignoré tant que le contrôleur est en "
                                     "mode TEST (interrupteur vers le haut).", "erreur")
            self.lien.envoyer(trame)
            self.derniere_trame = trame
            self.log_fil(f"Envoyé : {F.lisible(trame)}", "ok")
            if verifier:
                self.log_fil(f"Vérification dans {delai} s (rotation des palettes)...")
                self._attendre(delai)
                reps = self._questionner(adresse, "S0R1R2")
                if reps and len(reps) >= 2:
                    r1 = F.ligne_relue(reps[1], "R1")
                    if r1 and set(r1) <= {"0"}:
                        self.log_fil("Toutes les palettes sont en place.", "ok")
                    else:
                        self.log_fil("Au moins une palette n'est pas en place (R1).", "alerte")

        self._lancer("Affichage", travail)
        self._planifier_maintien()

    def effacer(self) -> None:
        try:
            trame = F.message_affichage(self._adresse(), [F.NEUTRE * len(F.CHAMPS)])
        except ValueError as e:
            self.log(str(e), "erreur")
            return
        adresse = self._adresse()
        envoi_seul = self.envoi_seul()

        def travail():
            if not envoi_seul:
                self._questionner(adresse, "M2S0")
            self.lien.envoyer(trame)
            self.derniere_trame = trame
            self.log_fil("Tableau mis au neutre.", "ok")

        self._lancer("Effacement", travail)

    def lire_etat(self) -> None:
        try:
            adresse = self._adresse()
        except ValueError as e:
            self.log(str(e), "erreur")
            return
        self.log(f"Lecture de l'état du tableau {adresse:03d}...")
        self._lancer("Lecture", lambda: self._questionner(adresse, "M2S0S1S2S3S4R4R3R2R1"))

    def reinitialiser(self) -> None:
        def travail():
            self.lien.envoyer_break()
            self.log_fil("BREAK envoyé : le contrôleur se réinitialise (doc. 0100.054.03 "
                         "§2.6). Renvoie l'affichage.", "ok")
        self._lancer("Réinitialisation", travail)

    def chercher_tableau(self) -> None:
        if self.recherche_en_cours == "tableau":
            self.arret_recherche.set()
            return
        if self.occupe:
            return
        self.arret_recherche.clear()
        self.log("Recherche des adresses 000 à 255 (~45 s ; recliquer pour arrêter)...")

        def travail():
            ancien = self.lien.timeout
            self.lien.timeout = 0.15
            trouves = []
            try:
                for a in range(256):
                    if self.arret_recherche.is_set():
                        self.log_fil("Recherche arrêtée.", "alerte")
                        break
                    if a % 32 == 0:
                        self.log_fil(f"  ... adresses {a:03d}-{min(a + 31, 255):03d}")
                    _, reps, brut = self.lien.questionner(a, "S0")
                    if reps and reps[0]:
                        trouves.append(a)
                        self.log_fil(f"Tableau trouvé à l'adresse {a:03d} ({reps})", "ok")
            finally:
                self.lien.timeout = ancien
            if trouves:
                self.file_ui.put(lambda: self.var_adresse.set(str(trouves[0])))
            elif not self.arret_recherche.is_set():
                self.log_fil("Aucun tableau n'a répondu : essaie une autre vitesse/format.",
                             "erreur")

        self.recherche_en_cours = "tableau"
        self._lancer("Recherche", travail)

    # ===================================================== maintien
    def _annuler_maintien(self) -> None:
        if self.id_maintien is not None:
            self.after_cancel(self.id_maintien)
            self.id_maintien = None

    def _planifier_maintien(self) -> None:
        self._annuler_maintien()
        if (self.var_maintenir.get() and self.lien is not None
                and self.cible_connectee == CIBLE_TABLEAU):
            delai = INTERVALLE_RENVOI_MS if self.envoi_seul() else INTERVALLE_MAINTIEN_MS
            self.id_maintien = self.after(delai, self._maintien)

    def _maintien(self) -> None:
        self.id_maintien = None
        if (self.lien is None or not self.var_maintenir.get()
                or self.cible_connectee != CIBLE_TABLEAU):
            return
        if self.occupe:
            self._planifier_maintien()
            return
        try:
            adresse = self._adresse()
        except ValueError:
            self._planifier_maintien()
            return
        trame = self.derniere_trame

        if self.envoi_seul():
            if trame is None:
                self._planifier_maintien()
                return
            def travail():
                self.lien.envoyer(trame)
                self.log_fil("Maintien : affichage renvoyé (évite la mise au neutre après 8 min).")
        else:
            def travail():
                _, reps, brut = self.lien.questionner(adresse, "S0")
                if not brut:
                    self.log_fil("Maintien : pas de réponse au S0.", "alerte")
                    return
                c = F.caractere_status(reps[0], "S0") if reps else None
                if c and F._bits(c) & 0x03 and trame:
                    # PF (redémarrage) ou TO (mise au neutre) : on renvoie le texte
                    self.log_fil(f"Maintien : S0='{c}' -> texte renvoyé.", "alerte")
                    self.lien.envoyer(trame)

        self._lancer("Maintien", travail)
        self._planifier_maintien()

    # ===================================================== actions modules
    def _champ_sierre(self) -> Optional[F.Champ]:
        lib = self.var_champ_mod.get()
        return next((c for c in F.CHAMPS if c.libelle == lib), None)

    def _texte_pour(self, valeur: str) -> str:
        """Texte imprimé sur la palette n° valeur du module de Sierre choisi."""
        champ = self._champ_sierre()
        try:
            pos = int(valeur)
        except ValueError:
            return ""
        if champ is None:
            return ""
        if 0 <= pos < champ.positions:
            return f"« {F.texte_position(champ, pos)} »"
        return f"(hors plage 0-{champ.positions - 1})"

    def _maj_texte_position(self) -> None:
        self.lb_texte_pos.configure(text=self._texte_pour(self.var_pos_mod.get()))
        self.lb_texte_calib.configure(text=self._texte_pour(self.var_pos_calib.get()))

    def _choisir_module_sierre(self) -> None:
        """Préremplit les cases 3 et 4 d'après le module choisi (tableau de Sierre)."""
        champ = self._champ_sierre()
        if champ is None:
            self.lb_module_sierre.configure(text="")
        else:
            grand = champ.cle in GRANDS_SIERRE
            self.var_nb_pos.set(str(champ.positions))
            self.var_grand.set(grand)
            rang = [c.cle for c in F.CHAMPS].index(champ.cle)
            self.lb_module_sierre.configure(
                text=f"{champ.positions} positions, {'> 180 mm' if grand else '150 mm'}\n"
                     f"adresse probable {rang} (à vérifier)")
        self._maj_texte_position()

    def _changer_grand(self) -> None:
        """Case 3 : la limite du courant en mouvement passe de < 110 à < 170 mA."""
        if self.var_i_rot.get() in COURANT_ROTATION.values():
            self.var_i_rot.set(COURANT_ROTATION[self.var_grand.get()])
        self._maj_limites()

    def _maj_limites(self) -> None:
        nb = self.var_nb_pos.get()
        self.lb_type_code.configure(text=f"type {TYPE_PAR_POSITIONS.get(nb, '?')}")
        self.lb_limite_rot.configure(text=COURANT_ROTATION[self.var_grand.get()])
        lim = LIMITES_PULSES.get(nb)
        self.lb_limites.configure(text=f"Limites : {lim[0]} à {lim[1]}" if lim else "Limites : —")
        n = self.var_pulses2.get()
        if n == 0 or lim is None:
            couleur = TEXTE_NORMAL
        else:
            couleur = VERT if lim[0] <= n <= lim[1] else ROUGE
        self.lb_pulses2.configure(text_color=couleur)
        self.lb_etiquette.configure(text=self.var_adr_mod.get())

    # -- navigation entre les fenêtres
    def _aller_page(self, n: int) -> None:
        self.page_mod = n
        for k, page in self.pages_mod.items():
            if k == n:
                page.grid()
            else:
                page.grid_remove()
        self.lb_titre_palinc.configure(text=f"Palinc Test {n:02d}")
        self.lb_msg_palinc.configure(text="")
        for w in self.suite3:
            (w.grid if self.calib_demarree else w.grid_remove)()
        for w in self.suite4:
            (w.grid if self.calib_validee else w.grid_remove)()
        visibles = {
            0: (self.bt_demarrer,),
            1: (self.bt_precedent, self.bt_suivant, self.bt_redemarrer),
            3: (self.bt_precedent, self.bt_suivant, self.bt_redemarrer),
            4: ((self.bt_precedent, self.bt_redemarrer) if self.calib_validee
                else (self.bt_precedent, self.bt_suivant, self.bt_redemarrer)),
            5: (self.bt_protocoler, self.bt_sans_protocole),
        }[n]
        for b in self.boutons_nav:
            (b.grid if b in visibles else b.grid_remove)()

    def _message(self, texte: str) -> None:
        """Message d'erreur de la fenêtre (comme les boîtes de Palinc) + journal."""
        self.lb_msg_palinc.configure(text=texte)
        self.log(texte, "erreur")

    def _message_fil(self, texte: str) -> None:
        self.file_ui.put(lambda: self._message(texte))

    def _bus_pret(self) -> bool:
        if self.lien is None or self.cible_connectee != CIBLE_MODULES:
            self._message("Pas connecté au bus des modules : fenêtre 00, [Démarrer].")
            return False
        return True

    def _reinit_procedure(self) -> None:
        self.calib_demarree = False
        self.calib_validee = False
        self.var_pulses1.set(0)
        self.var_pulses2.set(0)

    def _abandon_calibration(self) -> None:
        if self.calib_demarree and not self.calib_validee:
            self.log("Calibration interrompue avant [Suivant] de la fenêtre 04 : le module "
                     "attend peut-être encore sa position ; refaire la calibration.", "alerte")
        self._reinit_procedure()

    def demarrer(self) -> None:
        """Fenêtre 00 : ouvre le port en mode modules, puis fenêtre 01."""
        if self.lien is not None and self.cible_connectee != CIBLE_MODULES:
            self._message("Le port est connecté au tableau : [Déconnecter] d'abord.")
            return
        if self.lien is None:
            if self.vue != VUE_MODULES:
                self.montrer_vue(VUE_MODULES)
            self.basculer_connexion()
            if self.lien is None:
                self._message("Port non ouvert : voir le journal.")
                return
        self._reinit_procedure()
        self._aller_page(1)

    def precedent(self) -> None:
        n = self.page_mod
        if n == 1:
            self._aller_page(0)
        elif n == 3:
            self._abandon_calibration()
            self._aller_page(1)
        elif n == 4:
            # « Si PULSE hors limites, presser [Précédent] pour recalibrer » :
            # retour en 03, où [Suivant] relance la calibration
            self._abandon_calibration()
            self._aller_page(3)

    def suivant(self) -> None:
        {1: self._suivant_01, 3: self._suivant_03, 4: self._suivant_04}.get(
            self.page_mod, lambda: None)()

    def redemarrer(self) -> None:
        if self.page_mod == 4 and self.calib_validee:
            self._vers_protocole()
            return
        self._abandon_calibration()
        self._aller_page(1)

    # -- fenêtre 01
    def _suivant_01(self) -> None:
        """Vérifie le module (réponse, nombre de positions), change son adresse si
        la case 6 diffère, puis le fait tourner (fenêtre 03)."""
        if not self._bus_pret():
            return
        try:
            a = self._adr_module()
            n = int(self.var_nouv_adr.get())
            if not 0 <= n <= 254:
                raise ValueError("6. Adresse de la palette : 0 à 254 (255 = module neuf)")
        except ValueError as e:
            self._message(str(e))
            return
        nb = self.var_nb_pos.get()
        attendu = TYPE_PAR_POSITIONS[nb]
        limite = COURANT_ROTATION[self.var_grand.get()]
        if n != a and not self.confirmer(
                "Changer l'adresse",
                f"Changer l'adresse du module {a:03d} en {n:03d} ?\n\n"
                f"Deux modules à la même adresse se brouillent : le programme vérifie "
                f"d'abord qu'aucun module ne répond à {n:03d}."):
            return

        def travail():
            i = self.lien.infos(a)
            if i["position"] is None and i["type"] is None:
                self._message_fil(f"La palette ne répond pas (adresse {a:03d}).")
                return
            t = i["type"]
            if t is not None and t != attendu:
                self._message_fil(
                    f"Nombre de positions erreur : le module {a:03d} annonce le type "
                    f"{M.decrire_type(t)}, la case 4 indique {nb} (type {attendu}). Ce "
                    f"programme ne réécrit pas le type : corriger la case 4, ou Palinc_Test.")
                return
            if t is None:
                self.log_fil(f"Module {a:03d} : type non lu, nombre de positions non vérifié.",
                             "alerte")
            adr = a
            if n != a:
                if self.lien.position(n) is not None:
                    self._message_fil(f"Adresse erreur : un module répond déjà à l'adresse {n:03d}.")
                    return
                self.lien.changer_adresse(a, n)
                time.sleep(0.2)
                if self.lien.position(n) is None:
                    self._message_fil(f"Adresse erreur : aucune réponse à la nouvelle adresse "
                                      f"{n:03d} ; relire le module à l'ancienne ({a:03d}).")
                    return
                self.log_fil(f"Adresse changée : {a:03d} -> {n:03d} (confirmée).", "ok")
                adr = n
            self.log_fil(f"Module {adr:03d} : {M.decrire_type(t)}, série "
                         f"{M.format_serie(i['serie'])}.", "ok")
            self._tourner_bus(adr, nb, limite)

            def maj():
                if adr != a:
                    if self.arbre.exists(f"m{a}"):
                        self.arbre.delete(f"m{a}")
                    self.var_adr_mod.set(str(adr))
                self._maj_arbre(adr, t, i["position"])
                self.var_serie.set(serie_decimale(i["serie"]))
                self._aller_page(3)
            self.file_ui.put(maj)

        self._lancer("Palinc 01", travail)

    def _tourner_bus(self, a: int, nb_txt: str, limite: str) -> None:
        """(thread : aucune variable Tk ici) Un tour presque complet : les palettes
        n'avancent que dans un sens, aller à « position - 1 » les fait toutes défiler."""
        p = self.lien.position(a)
        if p is None:
            self._message_fil(f"Ne tourne pas : la palette {a:03d} ne répond pas.")
            return
        nb = int(nb_txt)
        cible = (p - 1) % nb
        self.lien.aller(a, cible)
        self.log_fil(f"Module {a:03d} : un tour (position {p} -> {cible}). Mesurer le courant "
                     f"en mouvement ({limite} mA).", "ok")

    def tourner(self) -> None:
        if not self._bus_pret():
            return
        try:
            a = self._adr_module()
        except ValueError as e:
            self._message(str(e))
            return
        nb = self.var_nb_pos.get()
        limite = COURANT_ROTATION[self.var_grand.get()]
        self._lancer("Tourner", lambda: self._tourner_bus(a, nb, limite))

    # -- fenêtre 03
    def _suivant_03(self) -> None:
        if self.calib_demarree:
            self.var_pulses1.set(0)
            self._aller_page(4)
            return
        if not self._bus_pret():
            return
        try:
            a = self._adr_module()
        except ValueError as e:
            self._message(str(e))
            return

        def travail():
            self.lien.calibration_debut(a)
            self.log_fil(f"Module {a:03d} : calibration démarrée. [STEP] jusqu'à une palette "
                         f"imprimée, puis [Suivant].", "alerte")

            def maj():
                self.calib_demarree = True
                for w in self.suite3:
                    w.grid()
            self.file_ui.put(maj)

        self._lancer("Calibration", travail)

    # -- fenêtre 04
    def pulse(self, compteur: int) -> None:
        """[PULSE] : une impulsion moteur ; le compteur de la fenêtre avance."""
        if not self._bus_pret():
            return
        try:
            a = self._adr_module()
        except ValueError as e:
            self._message(str(e))
            return
        var = self.var_pulses1 if compteur == 1 else self.var_pulses2

        def travail():
            self.lien.impulsion(a)
            self.file_ui.put(lambda: var.set(var.get() + 1))
        self._lancer("PULSE", travail)

    def _suivant_04(self) -> None:
        if not self._bus_pret():
            return
        try:
            a = self._adr_module()
            pos = int(self.var_pos_calib.get())
            nbmax = int(self.var_nb_pos.get())
            if not 0 <= pos < nbmax:
                raise ValueError(f"2. Position {pos} hors plage 0-{nbmax - 1}")
        except ValueError as e:
            self._message(str(e))
            return

        def travail():
            self.lien.calibration_valider(a, pos)
            time.sleep(0.2)
            lu = self.lien.position(a)
            if lu is None:
                self._message_fil(f"La palette ne répond pas (adresse {a:03d}).")
                return
            self.log_fil(f"Module {a:03d} : calibration enregistrée (position lue : {lu}).",
                         "ok" if lu == pos else "alerte")
            if lu != pos:
                self._message_fil(f"Position lue {lu} au lieu de {pos} : [Précédent] pour "
                                  f"recalibrer.")
            self.lien.aller(a, 0)
            self.log_fil(f"Module {a:03d} : retour en position 0. Attendre l'arrêt, puis "
                         f"[PULSE] jusqu'à ce qu'un feuillet tombe.", "ok")

            def maj():
                self.calib_validee = True
                self.var_pulses2.set(0)
                message = self.lb_msg_palinc.cget("text")
                self._aller_page(4)
                self.lb_msg_palinc.configure(text=message)
            self.file_ui.put(maj)

        self._lancer("Calibration", travail)

    # -- fenêtre 05
    def _vers_protocole(self) -> None:
        nb = self.var_nb_pos.get()
        n = self.var_pulses2.get()
        lim = LIMITES_PULSES.get(nb)
        valeurs = {"serie": self.var_serie.get(), "type": str(TYPE_PAR_POSITIONS[nb]),
                   "adresse": self.var_adr_mod.get(), "pulses": str(n),
                   "i_repos": self.var_i_repos.get(), "i_rot": self.var_i_rot.get()}
        for cle, v in valeurs.items():
            self.vars_protocole[cle].set(v)
        hors = lim is not None and not lim[0] <= n <= lim[1]
        self.var_remarque.set("Pulses hors limites" if hors else "OK")
        self._aller_page(5)

    def protocoler(self, ecrire: bool) -> None:
        if ecrire:
            valeurs = {cle: v.get() for cle, v in self.vars_protocole.items()}
            try:
                ecrire_protocole(FICHIER_PROTOCOLE, valeurs, self.var_remarque.get())
            except OSError as e:
                self._message(f"Impossible d'écrire {FICHIER_PROTOCOLE} : {e}")
                return
            self.log(f"Protocole ajouté à {FICHIER_PROTOCOLE}.", "ok")
        self._reinit_procedure()
        self._aller_page(1)

    # -- liste des modules, lecture, essai
    def _selection_module(self, evt=None) -> None:
        sel = self.arbre.selection()
        if sel:
            valeurs = self.arbre.item(sel[0], "values")
            self.var_adr_mod.set(str(int(valeurs[0])))
            if valeurs[2] not in ("", "?"):
                self.var_pos_mod.set(valeurs[2])

    def _maj_arbre(self, adresse: int, t: Optional[int], pos: Optional[int]) -> None:
        iid = f"m{adresse}"
        vals = (f"{adresse:03d}", M.decrire_type(t), "?" if pos is None else str(pos))
        if self.arbre.exists(iid):
            self.arbre.item(iid, values=vals)
        else:
            self.arbre.insert("", "end", iid=iid, values=vals)

    def chercher_modules(self) -> None:
        """[Rechercher adresse] : interroge les adresses 000 à 255."""
        if self.recherche_en_cours == "modules":
            self.arret_recherche.set()
            return
        if self.occupe or not self._bus_pret():
            return
        self.arret_recherche.clear()
        for iid in self.arbre.get_children():
            self.arbre.delete(iid)
        self.log("Recherche des modules 000 à 255 (~50 s ; recliquer pour arrêter)...")

        def travail():
            trouves = self.lien.chercher(
                0, 255, arret=self.arret_recherche.is_set,
                progression=lambda a: self.file_ui.put(
                    lambda: self.lb_progres_mod.configure(text=f"adresse {a:03d}")))
            for a, pos, t in trouves:
                self.file_ui.put(lambda a=a, pos=pos, t=t: self._maj_arbre(a, t, pos))
                self.log_fil(f"Module {a:03d} : position {pos}, type {M.decrire_type(t)}", "ok")
            fin = "arrêtée" if self.arret_recherche.is_set() else "terminée"
            self.log_fil(f"Recherche {fin} : {len(trouves)} module(s).",
                         "ok" if trouves else "alerte")
            if len(trouves) == 1:          # un seul module branché : comme Palinc
                self.file_ui.put(lambda: self.var_adr_mod.set(str(trouves[0][0])))
            if not trouves and not self.arret_recherche.is_set():
                self._message_fil("Aucun module : vérifier A/B, carte contrôleur retirée, 30 V, "
                                  "19200 bauds 8N2.")
            self.file_ui.put(lambda: self.lb_progres_mod.configure(text=""))

        self.recherche_en_cours = "modules"
        self._lancer("Recherche modules", travail)

    def lire_module(self) -> None:
        """[?] : lit type, numéro de série et position du module."""
        if not self._bus_pret():
            return
        try:
            a = self._adr_module()
        except ValueError as e:
            self._message(str(e))
            return

        def travail():
            i = self.lien.infos(a)
            if i["position"] is None and i["type"] is None:
                self._message_fil(f"La palette ne répond pas (adresse {a:03d}).")
                return
            txt = (f"module {a:03d} : position {i['position']}, type {M.decrire_type(i['type'])}, "
                   f"série {M.format_serie(i['serie'])}, version {M.format_version(i['version'])}")
            self.log_fil(txt, "ok")

            def maj():
                self.lb_msg_palinc.configure(text="")
                self.lb_info_mod.configure(text=txt)
                self._maj_arbre(a, i["type"], i["position"])
                if i["position"] is not None:
                    self.var_pos_mod.set(str(i["position"]))
                self.var_serie.set(serie_decimale(i["serie"]))
                if i["type"] in POSITIONS_PAR_TYPE:
                    self.var_nb_pos.set(POSITIONS_PAR_TYPE[i["type"]])
                self.var_nouv_adr.set(str(a))
            self.file_ui.put(maj)

        self._lancer("Lecture module", travail)

    def aller_module(self) -> None:
        if not self._bus_pret():
            return
        try:
            a = self._adr_module()
            pos = int(self.var_pos_mod.get())
            if not 0 <= pos <= 79:
                raise ValueError(f"position {pos} hors plage 0-79")
        except ValueError as e:
            self.log(str(e), "erreur")
            return

        def travail():
            self.lien.aller(a, pos)
            self.log_fil(f"Module {a:03d} : aller à la position {pos}.", "ok")
        self._lancer("Aller", travail)

    def action_module(self, nom: str) -> None:
        """Step / STEP (pas), Zéro, impulsion isolée."""
        if not self._bus_pret():
            return
        try:
            a = self._adr_module()
        except ValueError as e:
            self.log(str(e), "erreur")
            return
        fonction = {"pas": self.lien.pas, "impulsion": self.lien.impulsion,
                    "zero": self.lien.zero}[nom]

        def travail():
            fonction(a)
            self.log_fil(f"Module {a:03d} : {nom}.", "ok")
        self._lancer(nom, travail)

    # ===================================================== réglages enregistrés
    def _appliquer_reglages(self, r: dict) -> None:
        """Réglages chargés (déjà validés) -> variables et sélecteurs."""
        self.var_port.set(r["port"])
        self.var_liaison.set(LIAISONS[r["liaison"]])
        self.var_adresse.set(str(r["adresse"]))
        self.var_delai_verif.set(str(r["delai_verif"]))
        self.var_maintenir.set(r["maintenir"])
        self.var_theme.set(next(lib for lib, mode in THEMES.items() if mode == r["theme"]))
        self.basculer_journal(r["journal_ouvert"])
        for c in F.CHAMPS:
            pos = r["composition"][c.cle]
            sel = self.selecteurs[c.cle]
            sel.position = c.positions - 1 if pos is None else pos
            sel.dessiner()

    def reglages_actuels(self) -> dict:
        """Réglages à enregistrer. Les champs en cours de saisie ne sont pas
        réécrits (une valeur illisible est enregistrée avec sa valeur par défaut)."""
        def entier(var: tk.StringVar, mini: int, maxi: int, defaut: int) -> int:
            try:
                return min(maxi, max(mini, int(var.get())))
            except ValueError:
                return defaut
        compo = {}
        for c in F.CHAMPS:
            pos = self.selecteurs[c.cle].position
            compo[c.cle] = None if pos == c.positions - 1 else pos
        return {"version": VERSION_REGLAGES, "port": self._port_choisi(),
                "liaison": "envoi_seul" if self.envoi_seul() else "relecture",
                "adresse": entier(self.var_adresse, 0, 255, F.ADRESSE_DEFAUT),
                "delai_verif": entier(self.var_delai_verif, DELAI_VERIF_MIN_S,
                                      DELAI_VERIF_MAX_S, DELAI_VERIF_S),
                "maintenir": bool(self.var_maintenir.get()),
                "theme": THEMES.get(self.var_theme.get(), "system"),
                "journal_ouvert": self.journal_ouvert, "composition": compo}

    def _suivre_reglages(self) -> None:
        """Toute modification enregistre les réglages 1 s plus tard."""
        for v in (self.var_port, self.var_liaison, self.var_adresse, self.var_delai_verif,
                  self.var_maintenir, self.var_theme):
            v.trace_add("write", lambda *a: self._planifier_sauvegarde())

    def _planifier_sauvegarde(self) -> None:
        if self.id_sauvegarde is not None:
            self.after_cancel(self.id_sauvegarde)
        self.id_sauvegarde = self.after(DELAI_SAUVEGARDE_MS, self.sauvegarder)

    def sauvegarder(self) -> bool:
        if self.id_sauvegarde is not None:
            self.after_cancel(self.id_sauvegarde)
        self.id_sauvegarde = None
        try:
            ecrire_reglages(self.fichier_reglages, self.reglages_actuels())
            return True
        except OSError as e:          # disque plein, droits, fichier verrouillé...
            self.log(f"Réglages non enregistrés ({self.fichier_reglages}) : {e}", "alerte")
            return False

    # ===================================================== fermeture
    def quitter(self) -> None:
        self.sauvegarder()
        self._annuler_maintien()
        if self.id_file is not None:
            self.after_cancel(self.id_file)
            self.id_file = None
        self.arret_recherche.set()
        if self.lien is not None:
            try:
                self.lien.fermer()
            except OSError:
                pass
        # CustomTkinter planifie ses propres minuteurs (échelle DPI, redessin) :
        # on les annule pour éviter les « invalid command name » à la fermeture
        # (annulation côté Tcl seulement : destroy() supprime ensuite les commandes)
        for ident in self.tk.splitlist(self.tk.call("after", "info")):
            self.tk.call("after", "cancel", ident)
        self.destroy()


def main() -> None:
    ctk.set_appearance_mode("system")
    ctk.set_default_color_theme("blue")
    app = Application()
    app.mainloop()


if __name__ == "__main__":
    main()
