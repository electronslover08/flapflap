#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
fia_flapflap.py - Pilote d'un tableau de quai CFF à palettes (P5v(3), Sierre)
via le contrôleur COTAP-I (Passenger Electronics / ANNAX).

Protocole utilisé : protocole hôte "Fallblatt Anzeigetafel" (doc. 0100.054.03),
le même que celui du Display Server CFF :

    <SOH><DC2>aaa<STX><ERP>ffffffff<EOT>      (tableau de Sierre : une seule face)

    SOH = 0x01, DC2 = 0x12, aaa = adresse du tableau sur 3 chiffres (000-255),
    STX = 0x02, ERP = 0x0C (efface l'image et ramène le curseur au début),
    EOT = 0x04. (Le protocole prévoit NL = 0x0A entre deux faces ; le tableau
    de Sierre n'en a qu'une : seule la face 1 est envoyée.)
    Sans ERP (ou HOME), le 2e message s'écrirait à la suite du 1er, dans la
    colonne fictive invisible : seul le 1er message après la mise sous tension
    s'afficherait (doc. 0100.054.03 §2.3, §2.6).
    Chaque caractère "f" est le CODE ASCII de la palette voulue pour un module,
    dans l'ordre : heure, minute, retard, catégorie, via 1, remarque, via 2,
    destination. '@' = module absent (pas d'erreur de relecture).

Liaison série par défaut : 9600 bauds, 7 bits, parité paire, 1 stop (7E1).
La vitesse réelle dépend des cavaliers J2/2-J2/4 de la carte contrôleur.

Interrupteur de la carte contrôleur : vers le BAS (« Betrieb »). Vers le haut,
c'est le mode TEST : le contrôleur ignore le texte envoyé par le PC.

Réglage qui fonctionne sur le tableau de Sierre (essais du 25.10.2026) :
liaison RS232 (adaptateur USB-série sur le connecteur DB25 « PC RS232 » du
COTAP-I), envoi seul (aucune question), RTS levé en permanence.
Le BREAK avant l'affichage (Palinc_Test §10) n'a rien changé lors des essais du
26.10.2026 : il n'est plus envoyé par défaut (--break-avant pour l'essayer).

Options : --relecture (questions S0/R1/R2, liaison avec voie de retour),
--rts-emission (RTS levé seulement pendant l'émission, comme Palinc_Test).

Exemples (Windows ; adresse par défaut 20) :
    py fia_flapflap.py liste destination
    py fia_flapflap.py --port COM5 afficher --depart 14:32 ^
        --categorie Direct --via1 Sion --via2 Martigny --destination Lausanne
    py fia_flapflap.py --port COM5 reinit           (BREAK : redémarre le contrôleur)
    py fia_flapflap.py --port COM5 infos            (liaison avec voie de retour)
    py fia_flapflap.py --dry-run afficher --depart 7:05 --destination Brig

Dépendance : pyserial  (py -m pip install pyserial)
"""

from __future__ import annotations

import argparse
import sys
import time
import unicodedata
from dataclasses import dataclass
from typing import Callable, Dict, List, Optional, Sequence, Tuple

# --------------------------------------------------------------------------
# Caractères de contrôle du protocole (doc. 0100.054.03, chap. 4)
# --------------------------------------------------------------------------
SOH = 0x01   # début de message
STX = 0x02   # début du bloc affichage / séparateur de réponses
EOT = 0x04   # fin de message -> déclenche le positionnement des palettes
NL = 0x0A    # nouvelle ligne (face suivante)
HOME = 0x08  # curseur au début de l'image (1re palette de la 1re ligne)
ERP = 0x0C   # efface l'image et ramène le curseur au début (HOME)
DC2 = 0x12   # adressage individuel
DC3 = 0x13   # bloc commandes / questions

# Caractères autorisés dans un bloc STX : 0x20 (neutre) à 0x5F.
# Tout octet < 0x20 est un code de contrôle (SOH, STX, EOT, HOME, NL, ERP...)
# et casserait le message.
CODE_MIN = 0x20
CODE_MAX = 0x5F

# --------------------------------------------------------------------------
# Codage palettes (feuilles Omega 3024-536C / 3024-537C, FIA Sierre.xlsx)
# --------------------------------------------------------------------------
# Modules 40 positions (heures, retard) : A..Z [ - 1..9 0 . <neutre>
CODES_40 = "ABCDEFGHIJKLMNOPQRSTUVWXYZ[-1234567890. "
# Modules 62 positions : 0x21..0x3E, puis 0x41..0x5F, puis <neutre>
# ('?' et '@' ne sont pas utilisés ; '@' signifie "module absent")
CODES_62 = "".join(chr(c) for c in range(0x21, 0x3F)) + \
           "".join(chr(c) for c in range(0x41, 0x60)) + " "

assert len(CODES_40) == 40, len(CODES_40)
assert len(CODES_62) == 62, len(CODES_62)
NEUTRE = " "  # position sans texte (dernière palette)
# Codes rendus par R2 et R3 autrement qu'envoyés, modules de 40 : « Z » revient
# « & » (vrai tableau, 24.12.2026) ; « [ » a aussi le code « ' » (3024-536C).
CODES_40_RELUS = {"&": 25, "'": 26}
# R2 rend ce caractère pour un module que le contrôleur n'a pas relu (vrai
# tableau, 24.12.2026).
NON_RELU = "`"


# « Module absent » (doc. 0100.054.03 §2.3.2, caractère '@') : le contrôleur ne
# pilote plus ce module et n'en signale plus les erreurs. Sert à mettre hors
# service un module défectueux (ex. qui tourne sans arrêt).
POSITION_ABSENTE = -1


def code_palette(nb_positions: int, position: int) -> str:
    """Retourne le caractère ASCII à envoyer pour une position de palette."""
    if position == POSITION_ABSENTE:
        return "@"
    table = CODES_40 if nb_positions == 40 else CODES_62
    if not 0 <= position < len(table):
        raise ValueError(f"position {position} hors plage 0-{len(table) - 1} "
                         f"pour un module {nb_positions} positions")
    return table[position]


def position_depuis_code(nb_positions: int, code: str) -> Optional[int]:
    table = CODES_40 if nb_positions == 40 else CODES_62
    idx = table.find(code)
    if idx < 0 and nb_positions == 40:
        return CODES_40_RELUS.get(code)
    return idx if idx >= 0 else None


def position_minute(minute: int) -> int:
    """Le rouleau des minutes commence à 31 : pos 0 = 31 ... pos 28 = 59,
    pos 29 = vide, pos 30 = 00 ... pos 60 = 30, pos 61 = neutre."""
    if not 0 <= minute <= 59:
        raise ValueError(f"minute {minute} invalide (0-59)")
    return minute - 31 if minute >= 31 else minute + 30


def minute_depuis_position(pos: int) -> Optional[int]:
    if 0 <= pos <= 28:
        return pos + 31
    if 30 <= pos <= 60:
        return pos - 30
    return None


# --------------------------------------------------------------------------
# Textes sérigraphiés du tableau de Sierre (FIA Sierre.xlsx / 5494 SER 2017)
# (La 5494-506 décrit une face 2 en allemand : le tableau de Sierre n'en a pas.)
# --------------------------------------------------------------------------
TEXTES_RETARD = {
    1: "env. 1 minute plus tard", 2: "env. 2 minutes plus tard",
    3: "env. 3 minutes plus tard", 4: "env. 4 minutes plus tard",
    5: "env. 5 minutes plus tard", 6: "env. 6 minutes plus tard",
    7: "env. 7 minutes plus tard", 8: "env. 8 minutes plus tard",
    9: "env. 9 minutes plus tard", 10: "env. 10 minutes plus tard",
    11: "env. 11 minutes plus tard", 12: "env. 12 minutes plus tard",
    13: "env. 13 minutes plus tard", 14: "env. 14 minutes plus tard",
    15: "env. 15 minutes plus tard", 16: "env. 16 minutes plus tard",
    17: "env. 17 minutes plus tard", 18: "env. 18 minutes plus tard",
    19: "env. 19 minutes plus tard", 20: "env. 20 minutes plus tard",
    21: "env. 25 minutes plus tard", 22: "env. 30 minutes plus tard",
    23: "env. 35 minutes plus tard", 24: "env. 40 minutes plus tard",
    25: "env. 45 minutes plus tard", 26: "env. 50 minutes plus tard",
    27: "env. 55 minutes plus tard", 28: "env. 60 minutes plus tard",
    29: "env. 90 minutes plus tard", 30: "Suppression",
    31: "Train de remplacement", 32: "Détournement",
    33: "Attention aux annonces", 34: "Retard indéterminé",
    35: "Avec supplément",
}

# Logos identifiés sur le tableau réel (relevé du 25.10.2026) ; « v » imprimé
# à côté de certaines catégories = pictogramme œil (OEIL).
OEIL = "\U0001F441"
TEXTES_CATEGORIE = {
    1: "Autobus", 2: "Perturbation de trafic", 3: "EC", 4: "IC",
    5: "ICE", 6: "TGV", 7: "Train supplémentaire",
    8: "Train de remplacement", 9: "Train spécial",
    10: "Train pour exposition", 11: "Train militaire", 12: "Train à vapeur",
    13: "RX", 14: f"RX {OEIL}", 15: "CIS", 16: f"Regio {OEIL}",
    17: "Direct", 18: f"Direct {OEIL}", 19: "IR", 20: "Ne montez pas",
    21: "Parcours interrompu", 22: "Train supprimé",
    23: "Bus de remplacement", 24: "Voie hors service", 25: "EN",
    26: "TGV des Neiges", 27: "Spécial Intersoc", 29: "R Regio",
    31: "TGV lyria", 33: "IR 90", 36: "Betriebstörung",
    37: "Entlastungszug", 38: "Ersatzzug", 39: "Extrazug",
    40: "Messe-Extrazug", 41: "Militär-Extrazug", 42: "Dampfextrazug",
    43: "Schnellzug", 44: f"Schnellzug {OEIL}", 45: "Bitte nicht einsteigen",
    46: "Streckenunterbruch", 47: "Zug fällt aus", 48: "Ersatzbus",
    49: "Gleisausfall", 51: "Alpen-Express", 53: "RE Regio Express",
}

TEXTES_VIA1 = {
    1: "Ecoutez les", 2: "Ne montez pas", 3: "Sans arrêt jusqu'à",
    4: "Sans arrêt à", 5: "Réservation", 6: "Départ Place de la gare",
    7: "Tous les trains direction", 12: "Brig", 13: "Brig Domodossola",
    14: "Sion Lausanne", 15: "Sion", 16: "Salgesch", 17: "Leuk", 18: "Visp",
    19: "St-Léonard", 20: "Leuk Brig", 23: "Bitte Ansage",
    24: "Bitte nicht einsteigen", 25: "ohne Halt bis", 26: "ohne Halt in",
    27: "Reservation obligatorisch", 28: "Abfahrt auf dem Bahnhofplatz",
    29: "Alle Züge Richtung :", 31: "Brig Milano", 32: "Leuk Visp",
}

TEXTES_REMARQUE = {
    1: "Perturbation de trafic Ecouter les annonces", 2: "Train supprimé",
    3: "Pour sociétés et écoles", 4: "Renseignements au téléphone client",
    5: "Faire attention au changement de voie", 6: "Correspondance bus pour",
    7: "Renseignements au guichet", 8: "Retard intéterminé", 9: "montez",
    10: "Wagon réservé secteur A", 11: "Wagon réservé secteur B",
    12: "Wagon réservé secteur C", 13: "Wagon réservé secteur D",
    14: "Secteur A", 15: "Secteur B", 16: "Secteur C", 17: "Secteur D",
    18: "départ voie 1", 19: "départ voie 2", 20: "départ voie 3",
    21: "Groupes secteur A", 22: "Groupes secteur B",
    23: "Groupes secteur C", 24: "Groupes secteur D",
    25: "Sans arrêt jusqu'à Brig", 26: "Sans arrêt jusqu'à Visp",
    27: "Sans arrêt jusqu'à Leuk", 28: "Sans arrêt à St-Maurice et Bex",
    29: "Sans arrêt jusqu'à Sion", 30: "Seulement en trafic international",
    31: "Réservation obligatoire", 32: "-11 122 222 ---",
    33: "112222112222", 34: "--2 222 211 ----", 35: "222 122 222 11-",
    36: "-22 222 11- ---", 37: "-22 212 222 211", 38: "222 222 X11 11-",
    39: "-22 222 2X1 111", 40: "LCL LCC 222 21-",
    41: "Correspondance bus sur la place de la gare",
    43: "--- 11B 222 ---", 44: "--- -LL CCC ---",
    46: "Sans arrêt de Sion à Montreux", 48: "-22 221 112 2--",
    49: "-22 221 112 22-", 50: "222221122122", 51: "--- --- 221 ---",
    52: "--- --- 122 ---", 53: "--- --2 212 21-",
}

TEXTES_VIA2 = {
    1: "annonces svpl.", 2: "svpl.", 3: "Ne montez pas", 4: "beachten",
    5: "Bitte nicht einsteigen", 6: "St-Maurice", 7: "Montreux",
    8: "Lausanne", 9: "Basel", 10: "Leuk", 11: "Visp", 12: "Domodossola",
    13: "Brig", 14: "Milano", 15: "Biel/Bienne Basel", 16: "Vallorbe Dijon",
    17: "Stresa Arona", 18: "Bex", 19: "Leuk Brig", 20: "Sion",
    21: "Sion Lausanne", 22: "Martigny", 23: "Biel/Bienne Olten",
    24: "Biel/Bienne Zürich", 25: "Genève", 26: "Leuk Visp", 27: "Aigle",
    28: "Vevey", 29: "Biel/Bienne Delémont", 31: "Bologna Firenze",
    33: "Dortmund",
}

TEXTES_DESTINATION = {
    1: "svpl.", 2: "Wagon réservé secteur A", 3: "Wagon réservé secteur B",
    4: "Wagon réservé secteur C", 5: "Wagon réservé secteur D",
    6: "Correspondance bus pour", 7: "Reservierte Wagen Sektor A",
    8: "Reservierte Wagen Sektor B", 9: "Reservierte Wagen Sektor C",
    10: "Reservierte Wagen Sektor D", 11: "Anschluss Bus nach",
    12: "Genève Aéroport", 13: "Genève", 14: "Brig", 15: "Milano",
    16: "Domodossola", 17: "Bruxelles", 18: "Antwerpen", 19: "Den Haag",
    20: "Oostende", 21: "Roma / Venezia", 22: "Sion", 23: "St-Maurice",
    24: "Monthey", 25: "St-Gingolph", 26: "Lausanne", 27: "Paris",
    28: "Roma", 29: "Venezia", 30: "Nyon", 31: "Renens VD", 32: "Yverdon",
    33: "Morges", 34: "Neuchâtel", 35: "Basel SBB", 36: "Bern",
    37: "Zürich HB", 38: "Biel/Bienne", 39: "Le Bouveret", 40: "Lourdes",
    41: "Zürich Flughafen", 42: "Einsiedeln", 44: "Romanshorn",
    46: "Utrecht", 47: "Belgique", 48: "Hollande", 50: "Hamburg",
    51: "Dortmund",
}


@dataclass(frozen=True)
class Champ:
    cle: str
    libelle: str
    positions: int                 # 40 ou 62
    textes: Dict[int, str]


# Ordre = ordre des codes dans le message (PosOmegaTG 0..7), de gauche à
# droite et de haut en bas sur une face : ligne 1 H, Min, Retard, Catégorie ;
# ligne 2 Via 1, Remarque ; ligne 3 Via 2, Destination.
CHAMPS: Tuple[Champ, ...] = (
    Champ("heure", "Heure", 40, {h: f"{h}." for h in range(24)}),
    Champ("minute", "Minute", 62,
          {position_minute(m): f"{m:02d}" for m in range(60)}),
    Champ("retard", "Retard", 40, TEXTES_RETARD),
    Champ("categorie", "Catégorie", 62, TEXTES_CATEGORIE),
    Champ("via1", "Via 1", 62, TEXTES_VIA1),
    Champ("remarque", "Remarque", 62, TEXTES_REMARQUE),
    Champ("via2", "Via 2", 62, TEXTES_VIA2),
    Champ("destination", "Destination", 62, TEXTES_DESTINATION),
)
CHAMPS_PAR_CLE = {c.cle: c for c in CHAMPS}
CONFIG_R4_ATTENDUE = "".join("4" if c.positions == 40 else "6" for c in CHAMPS)

# Palettes encore dans les modules mais plus valables (fond jaune de la liste
# de sérigraphie). Elles s'envoient toujours ; l'application les signale.
OBSOLETES: Dict[str, Tuple[int, ...]] = {
    "categorie": (1, 2, 7, 8, *range(10, 15), 16, 18, 20, 21, 22, 24, 26, 27,
                  31, *range(36, 50), 51),
    "via1": (*range(1, 6), 7, *range(23, 30)),
    "remarque": (*range(1, 14), 18, 19, 20, *range(25, 32), 41, 46),
    "via2": (1, 4, 5),
    "destination": (*range(2, 12), 47, 48, 50, 51),
}


def _normaliser(texte: str) -> str:
    t = unicodedata.normalize("NFKD", texte)
    t = "".join(ch for ch in t if not unicodedata.combining(ch))
    return " ".join(t.lower().split())


def resoudre_valeur(champ: Champ, valeur: Optional[str]) -> int:
    """Convertit la valeur saisie en position de palette.

    - None / "" / "vide"  -> position neutre (sans texte)
    - "@" / "absent"      -> module absent (hors service, code '@')
    - "#12"               -> position 12 directement
    - heure  : "14"       -> 14 h
    - minute : "5"        -> 05
    - autre  : texte, sans tenir compte des majuscules ni des accents
    """
    neutre = champ.positions - 1
    if valeur is None:
        return neutre
    v = valeur.strip()
    if v == "" or v.lower() in ("vide", "neutre", "-"):
        return neutre
    if v.lower() in ("@", "absent", "module absent", "hors service"):
        return POSITION_ABSENTE
    if v.startswith("#"):
        try:
            pos = int(v[1:])
        except ValueError:
            raise ValueError(f"{champ.libelle} : position invalide « {v} »")
        if not 0 <= pos < champ.positions:
            raise ValueError(f"{champ.libelle} : position {pos} hors plage "
                             f"0-{champ.positions - 1}")
        return pos
    if champ.cle in ("heure", "minute"):
        try:
            n = int(v)
        except ValueError:
            raise ValueError(f"{champ.libelle} : nombre attendu, reçu « {v} »")
        if champ.cle == "heure":
            if not 0 <= n <= 23:
                raise ValueError(f"heure {n} invalide (0-23)")
            return n
        return position_minute(n)

    cible = _normaliser(v)
    exacts = [p for p, t in champ.textes.items() if _normaliser(t) == cible]
    if len(exacts) == 1:
        return exacts[0]
    partiels = [p for p, t in champ.textes.items() if cible in _normaliser(t)]
    candidats = exacts or partiels
    if len(candidats) == 1:
        return candidats[0]
    if not candidats:
        raise ValueError(f"{champ.libelle} : aucun texte ne correspond à « {v} ». "
                         f"Voir : liste {champ.cle}")
    choix = ", ".join(f"#{p} « {champ.textes[p]} »" for p in sorted(candidats))
    raise ValueError(f"{champ.libelle} : « {v} » est ambigu -> {choix}. "
                     f"Précise avec #position.")


def texte_position(champ: Champ, pos: int) -> str:
    if pos == POSITION_ABSENTE:
        return "(module absent)"
    if pos == champ.positions - 1:
        return "(neutre)"
    return champ.textes.get(pos, "(palette vide)")


# --------------------------------------------------------------------------
# Construction / analyse des messages
# --------------------------------------------------------------------------
def verifier_adresse(adresse: int) -> str:
    if not 0 <= adresse <= 255:
        raise ValueError(f"adresse {adresse} invalide (0-255)")
    return f"{adresse:03d}"


def verifier_codes(codes: str) -> None:
    for i, ch in enumerate(codes):
        o = ord(ch)
        if not CODE_MIN <= o <= CODE_MAX:
            raise ValueError(
                f"code interdit 0x{o:02X} en position {i} : seuls les caractères "
                f"0x20-0x5F sont permis (un octet < 0x20 est un code de contrôle "
                f"SOH/STX/EOT/NL... qui casse le message)")


def message_affichage(adresse: int, faces: Sequence[str]) -> bytes:
    """<SOH><DC2>aaa<STX><ERP>face1[<NL>face2]<EOT>

    Le contrôleur écrit chaque code à la position du curseur, qui avance et
    n'est PAS remis au début par EOT (doc. 0100.054.03 §2.3.2 : en fin de
    ligne, les caractères s'empilent dans une colonne fictive invisible).
    Seule l'initialisation (mise sous tension, BREAK) le remet au début
    (§2.6 « STX HOME »). Le bloc commence donc par ERP, comme les messages du
    Display Server CFF (doc. 5530.515.03 : « <STX><ERP>... »). Le
    positionnement des palettes n'a lieu qu'après EOT (§2.9) : effacer
    l'image en mémoire ne fait pas passer les palettes par le neutre."""
    if not faces:
        raise ValueError("au moins une face est nécessaire")
    for f in faces:
        verifier_codes(f)
    corps = "\n".join(faces)
    return (bytes([SOH, DC2]) + verifier_adresse(adresse).encode("ascii")
            + bytes([STX, ERP]) + corps.encode("ascii") + bytes([EOT]))


def message_questions(adresse: int, questions: str) -> bytes:
    """<SOH><DC2>aaa<DC3>questions<EOT>  (ex. "M2S0S1R4")"""
    verifier_codes(questions)
    return (bytes([SOH, DC2]) + verifier_adresse(adresse).encode("ascii")
            + bytes([DC3]) + questions.encode("ascii") + bytes([EOT]))


# Le caractère '@' signifie « module absent » (doc. 0100.054.03, 2.3.2) : le
# contrôleur ne pilote plus ce module et ne signale pas d'erreur de relecture.
ABSENT = "@"


def codes_face(positions: Sequence[int]) -> str:
    if len(positions) != len(CHAMPS):
        raise ValueError(f"{len(CHAMPS)} positions attendues, {len(positions)} reçues")
    return "".join(code_palette(c.positions, p) for c, p in zip(CHAMPS, positions))


def lisible(data: bytes) -> str:
    noms = {SOH: "<SOH>", STX: "<STX>", EOT: "<EOT>", NL: "<NL>", HOME: "<HOME>",
            ERP: "<ERP>", DC2: "<DC2>", DC3: "<DC3>", 0x0D: "<CR>", 0x20: "<_>"}
    out = []
    for b in data:
        if b in noms:
            out.append(noms[b])
        elif 0x20 < b < 0x7F:
            out.append(chr(b))
        else:
            out.append(f"<{b:02X}>")
    return "".join(out)


def hexa(data: bytes) -> str:
    return " ".join(f"{b:02X}" for b in data)


def analyser_reponse(data: bytes) -> Tuple[Optional[str], List[str]]:
    """Découpe <SOH><DC2>aaa<STX>rep1<STX>rep2...<EOT>.
    Retourne (adresse ou None, [réponses]). Tolère le mode M0 (NL en tête)."""
    if SOH not in data:
        return None, []
    data = data[data.index(SOH) + 1:]
    if EOT in data:
        data = data[:data.index(EOT)]
    adresse = None
    if data[:1] == bytes([DC2]) and len(data) >= 4:
        adresse = data[1:4].decode("ascii", "replace")
        data = data[4:]
    morceaux = data.split(bytes([STX]))
    reponses = [m.decode("ascii", "replace") for m in morceaux[1:]]
    # en mode M0 chaque séparateur est précédé d'un NL : on le retire
    reponses = [r[:-1] if r.endswith("\n") else r for r in reponses]
    return adresse, reponses


# --------------------------------------------------------------------------
# Décodage des status (doc. 0100.054.03, chap. 3.3 à 3.7)
# --------------------------------------------------------------------------
def _bits(c: str) -> int:
    return ord(c) & 0x1F


def decoder_s0(c: str) -> List[str]:
    b = _bits(c)
    msgs = []
    if b & 0x10:
        msgs.append("ET : erreur de transmission (voir S1)")
    if b & 0x08:
        msgs.append("AD : au moins une palette mal positionnée")
    if b & 0x04:
        msgs.append("LC : tableau en mode LOCAL/TEST -> le texte envoyé est IGNORÉ")
    if b & 0x02:
        msgs.append("PF : redémarrage (mise sous tension ou BREAK)")
    if b & 0x01:
        msgs.append("TO : plus de dialogue depuis 8 min -> tableau mis au neutre")
    return msgs or ["OK"]


def sans_ad(c: str) -> str:
    """S0 de Sierre sans le bit AD : le contrôleur cherche 8 modules qui n'existent
    pas, AD est toujours levé. R1 dit la même chose module par module."""
    return chr(ord(c) & ~0x08)


def decoder_s1(c: str) -> List[str]:
    b = _bits(c)
    msgs = []
    if b & 0x04:
        msgs.append("FE : erreur de trame (vitesse ou format série faux ?)")
    if b & 0x02:
        msgs.append("OE : débordement")
    if b & 0x01:
        msgs.append("PE : erreur de parité (le PC doit être en 7 bits parité PAIRE)")
    return msgs or ["transmission OK"]


def decoder_s2(c: str) -> List[str]:
    b = _bits(c)
    noms = ["FSP0 relais ligne", "FSP1 sortie OUT0", "FSP2 sortie OUT1"]
    actifs = [n for i, n in enumerate(noms) if b & (1 << i)]
    return [", ".join(actifs) + " : ON"] if actifs else ["toutes sorties OFF"]


def decoder_s3(c: str) -> List[str]:
    b = _bits(c)
    msgs = []
    if b & 0x04:
        msgs.append("interrupteur TEST local actionné")
    if b & 0x08:
        msgs.append("bouton AVANCE actionné")
    if b & 0x10:
        msgs.append("commande POSITION NEUTRE active")
    return msgs or ["aucune entrée active"]


def decoder_s4(c: str) -> List[str]:
    b = _bits(c)
    msgs = []
    if b & 0x08:
        msgs.append("test automatique")
    if b & 0x04:
        msgs.append("test local")
    if b & 0x02:
        msgs.append("position neutre (blanking)")
    if b & 0x01:
        msgs.append("balayage cyclique actif (mode normal piloté par PC)")
    return msgs or ["état après initialisation (pas encore de S0 reçu)"]


DECODEURS = {"S0": decoder_s0, "S1": decoder_s1, "S2": decoder_s2,
             "S3": decoder_s3, "S4": decoder_s4}

R4_SIGNIF = {"2": "2 pos.", "4": "40 pos.", "6": "62 pos.", "8": "80 pos.",
             "0": "non défini", "B": "2 pos. (absent)", "D": "40 pos. (absent)",
             "F": "62 pos. (absent)", "H": "80 pos. (absent)",
             "@": "non défini (absent)"}


def lignes_readback(rep: str, question: str) -> List[str]:
    lignes = [l for l in rep.replace("\r", "").split("\n")]
    while lignes and lignes[-1] == "":
        lignes.pop()
    # Certaines versions préfixent la réponse par la question (ex. "R2...")
    if lignes and lignes[0].startswith(question) and len(lignes[0]) == len(CHAMPS) + 2:
        lignes[0] = lignes[0][2:]
    return lignes


def ligne_relue(rep: str, question: str) -> str:
    """Relecture R1-R4 du tableau de Sierre : la première ligne. Le contrôleur est
    resté réglé pour deux faces : la deuxième ligne parle de modules qui n'existent
    pas, rien ne la lit."""
    return (lignes_readback(rep, question) or [""])[0]


def decrire_r2(lignes: List[str], question: str = "R2") -> List[str]:
    """Codes R2 ou R3 module par module (première ligne : voir `ligne_relue`)."""
    out = []
    for ligne in lignes[:1]:
        out.append(f"    codes « {ligne} »")
        if ligne and set(ligne) == {ABSENT}:
            out.append("    (modules déclarés absents)")
            continue
        if ligne and set(ligne) == {NON_RELU}:
            out.append("    (aucun module relu)")
            continue
        if len(ligne) != len(CHAMPS):
            out.append(f"    (longueur {len(ligne)}, {len(CHAMPS)} attendue : "
                       f"configuration différente de Sierre P5v(3) ?)")
            continue
        for champ, code in zip(CHAMPS, ligne):
            pos = position_depuis_code(champ.positions, code)
            if pos is not None:
                txt = texte_position(champ, pos)
            elif code == NON_RELU and question == "R2":
                txt = "module pas relu par le contrôleur"
            else:
                txt = "code inconnu"
            out.append(f"    {champ.libelle:<12} '{code}' -> pos {pos} : {txt}")
    return out


# --------------------------------------------------------------------------
# Liaison série
# --------------------------------------------------------------------------
MSG_PYSERIAL = "pyserial manque : installe-le avec  py -m pip install pyserial"
ADRESSE_DEFAUT = 20          # adresse du tableau de Sierre (cavaliers J1)
# Sans dialogue pendant 8 min, le tableau se met au neutre (bit TO) : en mode
# « envoi seul », on renvoie l'affichage toutes les 3 min (marge x2,7).
INTERVALLE_RENVOI_S = 180
# Attente après un BREAK avant d'envoyer l'affichage : le contrôleur (80188,
# programme en EPROM) redémarre ; durée non documentée, 2 s par prudence.
DELAI_APRES_BREAK_S = 2.0
# Questions : une par message, chaque réponse est vérifiée ; une réponse
# incomplète ou invalide est redemandée (essais du 26.10.2026 : réponses
# parfois incomplètes quand les 9 questions partaient dans un seul message).
ESSAIS_QUESTION = 3
# Pause après un message de commandes seules (M2...), qui n'a pas de réponse
PAUSE_COMMANDES_S = 0.05


def lister_ports() -> List[Tuple[str, str]]:
    """[(nom du port, description)], ex. [('COM5', 'USB-SERIAL CH340 (COM5)')]."""
    try:
        from serial.tools import list_ports
    except ImportError:
        raise RuntimeError(MSG_PYSERIAL)
    return sorted((p.device, p.description or p.device) for p in list_ports.comports())


def reponse_valide(question: str, rep: str, longueur: Optional[int] = None) -> bool:
    """Contrôle de forme d'une réponse (doc. 0100.054.03 §3.2.3) :
    S0..S4 -> « Sx? » avec ? entre '@' et '_' ;
    R1..R4 -> 1 ou 2 lignes de même longueur (= `longueur` si connue) : un octet
              perdu se voit ainsi sur les deux ; première ligne : R1 en 0/1/2, R4
              en 0 2 4 6 8 @ B D F H, R2/R3 en caractères imprimables 0x20-0x7E
              (le contrôleur ne rend pas toujours le code envoyé) ;
    N0     -> « Nxxx »."""
    if question[0] == "S":
        return (len(rep) == 3 and rep.startswith(question)
                and 0x40 <= ord(rep[2]) <= 0x5F)
    if question[0] == "R":
        lignes = lignes_readback(rep, question)
        if not 1 <= len(lignes) <= 2:
            return False
        n = longueur if longueur is not None else len(lignes[0])
        if not 1 <= n <= 80 or any(len(l) != n for l in lignes):
            return False
        permis = {"R1": "012", "R4": "02468@BDFH"}.get(question)
        if permis is not None:
            return not set(lignes[0]) - set(permis)
        return all(0x20 <= ord(c) <= 0x7E for c in lignes[0])
    if question == "N0":
        return len(rep) == 4 and rep.startswith("N")
    return bool(rep)


def caractere_status(rep: str, question: str) -> Optional[str]:
    """Extrait le caractère d'état d'une réponse « S0@ » (ou « @ »)."""
    c = rep[2:3] if rep.startswith(question) else rep[:1]
    return c or None


FIFO_EMISSION = 16   # octets : FIFO d'émission d'un UART 16550 / adaptateur USB


def duree_caractere(ser) -> float:
    """Durée d'un caractère sur la ligne (start + données + parité + stop)."""
    bits = 1 + ser.bytesize + (0 if ser.parity == "N" else 1) + ser.stopbits
    return bits / ser.baudrate


class PiloteRTS:
    """RTS levé uniquement pendant l'émission, comme Palinc_Test.

    Câble PC-COTAP-I (doc. 3380.525.03 §12) : le seul fil de contrôle relié est
    RTS du PC (broche 7) -> CTS du COTAP-I (broche 5), et Palinc_Test lève RTS
    avant d'émettre puis le rabaisse (palinc_test.cfg : « Compteur de RTS True
    avant le RTS False »). Au repos, RTS est donc BAS. Le même principe pilote
    le sens d'un convertisseur RS232-RS485 ou d'un adaptateur RS485 à
    commande RTS ; sans effet sur un adaptateur à commutation automatique.

    Usage :  with pilote: ser.write(...)
    """

    def __init__(self, ser, actif: bool, journal: Callable[[str], None],
                 attente_car: float = FIFO_EMISSION):
        self.ser = ser
        self.actif = actif
        # caractères à laisser sortir après flush() avant de rabaisser RTS :
        # 16 (FIFO pleine) sur le port RS232 du COTAP-I, où la réponse revient
        # par un autre fil ; 2 sur un bus RS485 semi-duplex, où le module
        # répond aussitôt sur la même paire (Palinc : « NT = 0 »).
        self.attente_car = attente_car
        self.disponible = True
        try:
            ser.dtr = True
            ser.rts = not actif          # repos : bas si RTS piloté, sinon haut
        except OSError as e:             # port virtuel (tests), lignes absentes
            self.disponible = False
            journal(f"  (RTS/DTR non pilotables sur ce port : {e})")

    def __enter__(self):
        if self.actif and self.disponible:
            self.ser.rts = True
            time.sleep(0.002)            # laisse le récepteur basculer
        return self

    def __exit__(self, *exc):
        self.ser.flush()                 # attend que le pilote ait tout transmis
        if self.actif and self.disponible:
            time.sleep(self.attente_car * duree_caractere(self.ser))
            self.ser.rts = False
        return False


class Liaison:
    def __init__(self, port: str, baud: int, format_serie: str,
                 timeout: float, verbeux: bool,
                 journal: Optional[Callable[[str], None]] = None,
                 rts_emission: bool = False):
        try:
            import serial  # pyserial
        except ImportError:
            raise RuntimeError(MSG_PYSERIAL)
        fmt = format_serie.upper()
        if (len(fmt) != 3 or fmt[0] not in "78" or fmt[1] not in "EON"
                or fmt[2] not in "12"):
            raise ValueError("format série attendu du type 7E1 ou 8N1")
        bits = {"7": serial.SEVENBITS, "8": serial.EIGHTBITS}[fmt[0]]
        parite = {"E": serial.PARITY_EVEN, "O": serial.PARITY_ODD,
                  "N": serial.PARITY_NONE}[fmt[1]]
        stop = {"1": serial.STOPBITS_ONE, "2": serial.STOPBITS_TWO}[fmt[2]]
        self.verbeux = verbeux
        self.journal = journal if journal is not None else print
        self.timeout = timeout
        self.ser = serial.Serial(port, baudrate=baud, bytesize=bits, parity=parite,
                                 stopbits=stop, timeout=0.05, write_timeout=2,
                                 rtscts=False, dsrdtr=False, xonxoff=False)
        self.rts = PiloteRTS(self.ser, rts_emission,
                             self.journal if verbeux else (lambda t: None))
        time.sleep(0.05)
        self.ser.reset_input_buffer()

    def fermer(self) -> None:
        self.ser.close()

    def envoyer_break(self, attente: float = 0.3) -> None:
        """BREAK de 250 ms : le contrôleur se réinitialise (doc. 0100.054.03
        §2.6 ; Palinc_Test §10 : « redémarre le COTAPI »)."""
        if self.verbeux:
            self.journal(f"  -> BREAK 250 ms, puis attente {attente:g} s")
        with self.rts:
            self.ser.send_break(duration=0.25)
        time.sleep(attente)
        self.ser.reset_input_buffer()

    def envoyer(self, trame: bytes) -> None:
        if self.verbeux:
            self.journal(f"  -> {lisible(trame)}")
            self.journal(f"     {hexa(trame)}")
        self.ser.reset_input_buffer()
        with self.rts:
            self.ser.write(trame)

    def lire_reponse(self, envoye: bytes = b"") -> bytes:
        """Lit jusqu'à EOT (réponse complète) ou expiration du délai.
        Si l'adaptateur renvoie l'écho de la trame émise (RS485 2 fils), cet
        écho est retiré et la lecture continue jusqu'à la vraie réponse."""
        fin = time.monotonic() + self.timeout
        buf = bytearray()
        echo_retire = False
        while time.monotonic() < fin:
            morceau = self.ser.read(256)
            if not morceau:
                continue
            buf += morceau
            if envoye and not echo_retire:
                if bytes(buf).startswith(envoye):
                    del buf[:len(envoye)]
                    echo_retire = True
                    if self.verbeux:
                        self.journal("  (écho de l'adaptateur ignoré)")
                elif envoye.startswith(bytes(buf)):
                    continue  # écho en cours de réception
            debut = buf.find(SOH)
            if debut >= 0 and EOT in buf[debut + 1:]:
                # petit délai pour récupérer un éventuel EOT final isolé
                time.sleep(0.02)
                buf += self.ser.read(256)
                break
        if self.verbeux:
            self.journal(f"  <- {lisible(bytes(buf)) or '(rien)'}")
        return bytes(buf)

    def questionner(self, adresse: int, questions: str, essais: int = ESSAIS_QUESTION
                    ) -> Tuple[Optional[str], List[str], bytes]:
        """Pose les questions UNE PAR MESSAGE et vérifie chaque réponse.

        Retourne (adresse lue, une réponse par question dans l'ordre de
        decouper_questions(), octets bruts reçus). Une réponse absente,
        tronquée ou invalide est redemandée jusqu'à `essais` fois ; après
        cela elle vaut "". Les commandes (M2, E0...) partent d'abord, seules.

        Pourquoi pas toutes les questions dans un message (doc. 0100.054.03
        le permet) : le contrôleur répond pendant qu'il reçoit encore (§3,
        « full duplex ») ; un caractère perdu décale toutes les réponses
        suivantes, et l'ancienne lecture les attribuait aux mauvaises questions."""
        paires = [questions[i:i + 2] for i in range(0, len(questions), 2)]
        commandes = "".join(p for p in paires if p[0] not in "SRN")
        liste = [p for p in paires if p[0] in "SRN"]
        brut_total = bytearray()
        if commandes:
            self.envoyer(message_questions(adresse, commandes))
            self.ser.flush()
            time.sleep(PAUSE_COMMANDES_S)
        adr: Optional[str] = None
        reps: List[str] = []
        longueur_r: Optional[int] = None      # longueur des lignes R (1re réponse R valide)
        repondu = False                       # le tableau a déjà envoyé quelque chose
        for q in liste:
            valide = ""
            precedent = None                  # 1re réponse R à confirmer
            for essai in range(1, essais + 1):
                trame = message_questions(adresse, q)
                self.envoyer(trame)
                brut = self.lire_reponse(trame)
                brut_total += brut
                if not brut and not repondu:
                    break                     # silence total : pas de tableau ici
                repondu = repondu or bool(brut)
                a, r = analyser_reponse(brut)
                candidat = r[0] if r else ""
                if reponse_valide(q, candidat, longueur_r):
                    n = len(lignes_readback(candidat, q)[0]) if q[0] == "R" else 0
                    # longueur des lignes encore inconnue et différente des 8
                    # modules de Sierre : accepter seulement si relue à l'identique
                    if (q[0] == "R" and longueur_r is None and n != len(CHAMPS)
                            and candidat != precedent):
                        precedent = candidat
                        continue
                    valide = candidat
                    adr = adr or a
                    if q[0] == "R" and longueur_r is None:
                        longueur_r = n
                    break
                if self.verbeux:
                    self.journal(f"  ({q} : réponse absente ou incomplète « {candidat} », "
                                 f"essai {essai}/{essais})")
            reps.append(valide)
        return adr, reps, bytes(brut_total)


def decouper_questions(questions: str) -> List[str]:
    """'M2S0S1R4' -> ['S0','S1','R4'] (seules les questions ont une réponse)."""
    q = [questions[i:i + 2] for i in range(0, len(questions), 2)]
    return [x for x in q if x[0] in "SRN"]


# --------------------------------------------------------------------------
# Commandes
# --------------------------------------------------------------------------
def cmd_liste(args: argparse.Namespace) -> int:
    champs = [CHAMPS_PAR_CLE[args.champ]] if args.champ else list(CHAMPS)
    for champ in champs:
        print(f"\n=== {champ.libelle} ({champ.cle}, module {champ.positions} positions)")
        for pos in range(champ.positions):
            txt = texte_position(champ, pos)
            if txt == "(palette vide)" and not args.tout:
                continue
            code = code_palette(champ.positions, pos)
            print(f"  #{pos:<3d} code '{code}' (0x{ord(code):02X})  {txt}")
    return 0


def formater_reponses(questions: List[str], reponses: List[str]) -> List[str]:
    """Décode les réponses du tableau en lignes de texte lisibles."""
    out: List[str] = []
    if len(reponses) < len(questions):
        out.append(f"  ! {len(reponses)} réponse(s) pour {len(questions)} question(s)")
    for q, rep in zip(questions, reponses):
        if not rep:
            out.append(f"  {q} : pas de réponse complète (redemandée {ESSAIS_QUESTION} fois)")
            continue
        if q in DECODEURS:
            c = caractere_status(rep, q)
            if not c:
                out.append(f"  {q} : réponse vide « {rep} »")
                continue
            lu = sans_ad(c) if q == "S0" else c
            out.append(f"  {q} = '{c}' : " + " ; ".join(DECODEURS[q](lu)))
        elif q == "R4":
            ligne = ligne_relue(rep, q)
            det = ", ".join(R4_SIGNIF.get(ch, f"?{ch}") for ch in ligne)
            out.append("  R4 (configuration des modules) :")
            out.append(f"    « {ligne} »  ({det})")
            if ligne != CONFIG_R4_ATTENDUE:
                out.append(f"    ! attendu pour Sierre P5v(3) : « {CONFIG_R4_ATTENDUE} » "
                           f"(H, Min, Retard, Catég., Via1, Rem., Via2, Dest.)")
        elif q == "R2":
            out.append("  R2 (palettes réellement affichées) :")
            out.extend(decrire_r2([ligne_relue(rep, q)], q))
        elif q == "R3":
            out.append("  R3 (codes reçus du PC et mémorisés) :")
            out.extend(decrire_r2([ligne_relue(rep, q)], q))
        elif q == "R1":
            ligne = ligne_relue(rep, q)
            out.append("  R1 (0 = palette OK, 1 = mal positionnée) :")
            out.append(f"    « {ligne} »")
            if "2" in ligne:
                out.append("    2 = pas encore contrôlée (aucun affichage depuis la mise sous tension).")
        else:
            out.append(f"  {q} : « {rep} »")
    return out


def alertes_etat(questions: List[str], reponses: List[str]) -> List[str]:
    """Problèmes qui empêchent l'affichage, avec l'action à faire."""
    alertes: List[str] = []

    def ajouter(msg: str) -> None:
        if msg not in alertes:
            alertes.append(msg)

    for q, rep in zip(questions, reponses):
        if q not in DECODEURS:
            continue
        c = caractere_status(rep, q)
        if not c:
            continue
        b = _bits(c)
        test = ("Le contrôleur est en mode TEST (interrupteur de la carte vers le HAUT) : "
                "il ignore le texte envoyé par le PC. Mets l'interrupteur vers le BAS "
                "(« Betrieb »), puis renvoie l'affichage.")
        bleu = ("Commande « position bleue » active (paire MSB+/MSB- ou entrée PN) : le "
                "tableau reste au neutre. Vérifie que la paire MSB n'est pas reliée à "
                "l'adaptateur ni court-circuitée.")
        if q == "S0":
            if b & 0x04:
                ajouter(test)
            if b & 0x10:
                ajouter("Erreur de transmission (voir S1) : vitesse ou format série faux ?")
        elif q == "S1":
            if b & 0x01:
                ajouter("Erreur de parité : le PC doit être en 7 bits, parité PAIRE (7E1).")
            if b & 0x04:
                ajouter("Erreur de trame : vitesse fausse (cavaliers J2) ou câblage A/B inversé.")
        elif q == "S3":
            if b & 0x04:
                ajouter(test)
            if b & 0x10:
                ajouter(bleu)
        elif q == "S4":
            if b & 0x0C:
                ajouter(test)
            if b & 0x02:
                ajouter(bleu)
    return alertes


def _afficher_reponses(questions: List[str], reponses: List[str]) -> None:
    for ligne in formater_reponses(questions, reponses):
        print(ligne)


def _ouvrir(args: argparse.Namespace) -> Liaison:
    if not args.port:
        sys.exit("Indique le port série avec --port (ex. --port COM5)")
    try:
        return Liaison(args.port, args.baud, args.format, args.timeout, args.verbeux,
                       rts_emission=args.rts_emission)
    except RuntimeError as e:
        sys.exit(str(e))


def _adresse_requise(args: argparse.Namespace) -> int:
    if args.adresse is None:
        sys.exit("Indique l'adresse du tableau avec --adresse (cavaliers J1 du "
                 "contrôleur ; Sierre : 010, 011, 020, 021, 030 ou 031). "
                 "Sinon lance la commande « chercher ».")
    return args.adresse


def cmd_infos(args: argparse.Namespace) -> int:
    adresse = _adresse_requise(args)
    questions = "M2S0S1S2S3S4R4R3R2R1"
    if args.dry_run:
        print(lisible(message_questions(adresse, questions)))
        print(hexa(message_questions(adresse, questions)))
        return 0
    lien = _ouvrir(args)
    try:
        if args.envoyer_break:
            lien.envoyer_break()
        adr, reps, brut = lien.questionner(adresse, questions)
    finally:
        lien.fermer()
    if not brut:
        print("Aucune réponse. Vérifier : adresse, port COM, vitesse/format "
              "(cavaliers J2), câble null-modem, alimentation du COTAP-I.")
        return 2
    print(f"Réponse de l'adresse {adr} :")
    q = decouper_questions(questions)
    _afficher_reponses(q, reps)
    for a in alertes_etat(q, reps):
        print("! " + a)
    return 0


def cmd_reinit(args: argparse.Namespace) -> int:
    """BREAK : le contrôleur se réinitialise (doc. 0100.054.03 §2.6) sans
    couper l'alimentation."""
    lien = _ouvrir(args)
    try:
        lien.envoyer_break()
    finally:
        lien.fermer()
    print("BREAK envoyé : le contrôleur se réinitialise (les palettes ne bougent pas).")
    return 0


def cmd_chercher(args: argparse.Namespace) -> int:
    lien = _ouvrir(args)
    trouves = []
    try:
        debut, fin = args.de, args.a
        for a in range(debut, fin + 1):
            print(f"\r  adresse {a:03d}...", end="", flush=True)
            _, reps, brut = lien.questionner(a, "S0")
            if reps and reps[0]:
                trouves.append((a, reps))
                print(f"\r  adresse {a:03d} : RÉPONSE {lisible(brut)}")
    finally:
        lien.fermer()
    print("\r" + " " * 30)
    if not trouves:
        print("Aucun tableau n'a répondu. Vérifier vitesse/format (--baud, --format) "
              "et le câble.")
        return 2
    for a, reps in trouves:
        print(f"Tableau trouvé à l'adresse {a:03d} ({reps})")
    return 0


def _envoyer_affichage(args: argparse.Namespace, face: str) -> int:
    adresse = _adresse_requise(args)
    trame = message_affichage(adresse, [face])      # une seule face
    print(f"Message : {lisible(trame)}")
    print(f"Hexa    : {hexa(trame)}")
    if args.dry_run:
        return 0
    lien = _ouvrir(args)
    try:
        if args.break_avant:
            # essai : redémarre le contrôleur (sans effet constaté le 26.10.2026)
            lien.envoyer_break(attente=DELAI_APRES_BREAK_S)
        if args.relecture:
            # 1) S0 : remet PF/TO à zéro et autorise le balayage cyclique
            _, reps, brut = lien.questionner(adresse, "M2S0S1")
            if not brut:
                print("! Pas de réponse au S0 : l'affichage est envoyé quand même. "
                      "Sans voie de retour, n'utilise pas --relecture.")
            else:
                _afficher_reponses(["S0", "S1"], reps)
                for a in alertes_etat(["S0", "S1"], reps):
                    print("! " + a)
        # 2) le texte ; EOT déclenche le positionnement (une période ≈ 12 s)
        lien.envoyer(trame)
        print("Envoyé. Les palettes tournent pendant ~12 s au maximum.")
        if args.verifier and args.relecture:
            time.sleep(13)
            _, reps, _ = lien.questionner(adresse, "S0R1R2")
            _afficher_reponses(["S0", "R1", "R2"], reps)
        if args.maintenir and not args.relecture:
            print(f"Maintien actif : affichage renvoyé toutes les {INTERVALLE_RENVOI_S} s "
                  "(sinon le tableau se met au neutre après 8 min). Ctrl+C pour arrêter.")
            while True:
                time.sleep(INTERVALLE_RENVOI_S)
                if args.break_avant:
                    lien.envoyer_break(attente=DELAI_APRES_BREAK_S)
                lien.envoyer(trame)
                print(f"  {time.strftime('%H:%M:%S')} affichage renvoyé")
        elif args.maintenir:
            print("Maintien actif (S0 toutes les 60 s, sinon le tableau se met au "
                  "neutre après 8 min). Ctrl+C pour arrêter.")
            while True:
                time.sleep(60)
                _, reps, brut = lien.questionner(adresse, "S0")
                etat = reps[0] if reps and reps[0] else "pas de réponse"
                print(f"  {time.strftime('%H:%M:%S')} S0 : {etat}")
                if reps and reps[0][2:3] and _bits(reps[0][2:3]) & 0x03:
                    # PF ou TO : le tableau a redémarré ou s'est mis au neutre
                    lien.envoyer(trame)
                    print("  -> texte renvoyé")
    except KeyboardInterrupt:
        print("\nArrêt.")
    finally:
        lien.fermer()
    return 0


def cmd_afficher(args: argparse.Namespace) -> int:
    valeurs: Dict[str, Optional[str]] = {c.cle: getattr(args, c.cle) for c in CHAMPS}
    if args.depart:
        try:
            h, m = args.depart.split(":")
        except ValueError:
            sys.exit("--depart attend HH:MM, par ex. 14:32")
        valeurs["heure"], valeurs["minute"] = h, m
    try:
        positions = [resoudre_valeur(c, valeurs[c.cle]) for c in CHAMPS]
    except ValueError as e:
        sys.exit(f"Erreur : {e}")
    for c, p in zip(CHAMPS, positions):
        print(f"  {c.libelle:<12} #{p:<3d} '{code_palette(c.positions, p)}'  "
              f"{texte_position(c, p)}")
    return _envoyer_affichage(args, codes_face(positions))


def cmd_effacer(args: argparse.Namespace) -> int:
    return _envoyer_affichage(args, NEUTRE * len(CHAMPS))


def cmd_brut(args: argparse.Namespace) -> int:
    try:
        verifier_codes(args.face1)
    except ValueError as e:
        sys.exit(f"Erreur : {e}")
    return _envoyer_affichage(args, args.face1)


# --------------------------------------------------------------------------
def construire_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(
        description="Pilote un tableau de quai CFF à palettes (P5v(3) Sierre) "
                    "via le contrôleur COTAP-I.",
        formatter_class=argparse.RawDescriptionHelpFormatter, epilog=__doc__)
    p.add_argument("--port", help="port série, ex. COM5 (Windows) ou /dev/ttyUSB0")
    p.add_argument("--adresse", type=int, default=ADRESSE_DEFAUT,
                   help=f"adresse du tableau (0-255), cavaliers J1 (défaut {ADRESSE_DEFAUT})")
    p.add_argument("--rts-emission", action="store_true",
                   help="lève RTS seulement pendant l'émission (comme Palinc_Test) ; "
                        "par défaut RTS reste levé, réglage qui fonctionne (RS232, Sierre)")
    p.add_argument("--relecture", action="store_true",
                   help="interroge le tableau (S0, R1, R2) : seulement si la liaison a une "
                        "voie de retour ; par défaut, envoi seul")
    p.add_argument("--baud", type=int, default=9600, help="vitesse (défaut 9600)")
    p.add_argument("--format", default="7E1",
                   help="bits/parité/stop (défaut 7E1, comme Palinc_Test et le DS CFF)")
    p.add_argument("--timeout", type=float, default=1.0,
                   help="attente d'une réponse en s (défaut 1.0)")
    p.add_argument("--break", dest="envoyer_break", action="store_true",
                   help="envoie un BREAK avant « infos » (réinitialise le contrôleur)")
    p.add_argument("--dry-run", action="store_true",
                   help="affiche le message sans rien envoyer")
    p.add_argument("-v", "--verbeux", action="store_true",
                   help="affiche les octets envoyés et reçus")
    sub = p.add_subparsers(dest="commande", required=True)

    s = sub.add_parser("liste", help="textes disponibles par module")
    s.add_argument("champ", nargs="?", choices=list(CHAMPS_PAR_CLE))
    s.add_argument("--tout", action="store_true", help="inclure les palettes vides")
    s.set_defaults(func=cmd_liste)

    s = sub.add_parser("infos", help="lit les status S0-S4 et R1-R4 du tableau")
    s.set_defaults(func=cmd_infos)

    s = sub.add_parser("reinit", help="envoie un BREAK : réinitialise le contrôleur")
    s.set_defaults(func=cmd_reinit)

    s = sub.add_parser("chercher", help="cherche l'adresse du tableau (S0 sur 000-255)")
    s.add_argument("--de", type=int, default=0)
    s.add_argument("--a", type=int, default=255)
    s.set_defaults(func=cmd_chercher)

    s = sub.add_parser("afficher", help="affiche un départ")
    s.add_argument("--depart", help="heure de départ HH:MM")
    for c in CHAMPS:
        s.add_argument(f"--{c.cle}", help=f"{c.libelle} : texte, nombre ou #position")
    s.add_argument("--verifier", action="store_true",
                   help="relit R1/R2 après 13 s pour vérifier les palettes")
    s.add_argument("--maintenir", action="store_true",
                   help="reste connecté et interroge S0 chaque minute")
    _options_break(s)
    s.set_defaults(func=cmd_afficher)

    s = sub.add_parser("effacer", help="met toutes les palettes au neutre")
    s.add_argument("--verifier", action="store_true")
    s.add_argument("--maintenir", action="store_true")
    _options_break(s)
    s.set_defaults(func=cmd_effacer)

    s = sub.add_parser("brut", help="envoie 8 codes ASCII bruts (expert)")
    s.add_argument("face1", help="8 caractères (codes : voir la commande liste)")
    s.add_argument("--verifier", action="store_true")
    s.add_argument("--maintenir", action="store_true")
    _options_break(s)
    s.set_defaults(func=cmd_brut)
    return p


def _options_break(s: argparse.ArgumentParser) -> None:
    s.add_argument("--break-avant", action="store_true",
                   help="envoie un BREAK (redémarrage du contrôleur) avant l'affichage ; "
                        "inutile depuis l'ajout de ERP, gardé pour essai")
    # ancienne option (BREAK par défaut jusqu'au 26.10.2026) : acceptée, sans effet
    s.add_argument("--sans-break", action="store_true", help=argparse.SUPPRESS)


def main(argv: Optional[Sequence[str]] = None) -> int:
    # console Windows redirigée (cp1252) : l'emoji œil ne doit pas faire planter
    if hasattr(sys.stdout, "reconfigure"):
        try:
            sys.stdout.reconfigure(errors="replace")
        except (ValueError, OSError):
            pass
    args = construire_parser().parse_args(argv)
    try:
        return args.func(args)
    except ValueError as e:
        print(f"Erreur : {e}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
