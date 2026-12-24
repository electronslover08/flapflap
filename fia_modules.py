#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
fia_modules.py - Programmation DIRECTE des modules à palettes (« Schaltwerke »)
sur le bus RS485 du tableau, sans passer par le contrôleur COTAP-I.

C'est ce que fait Palinc_Test en mode « No Cotapi » (doc. 3380.525.03 et
COTAP-I 3380.514.03 §6.2 : « le contrôleur est remplacé par un convertisseur
RS232-RS485 ; chaque module peut alors être adressé, testé et programmé »).

Branchement : l'adaptateur USB-RS485 (A/B) sur la paire de données du bus des
modules (bornier B8 « Schaltwerk-Daten » du COTAP-I), la carte contrôleur
RETIRÉE (sinon elle interroge les modules en permanence et brouille le bus),
l'alimentation 30 V des modules restant en service.

Protocole (Palinc_Test « 19200,N,8,2 » ; github.com/adfinis/sbb-fallblatt) :
    <BREAK> FF <commande> <adresse> [<valeur>]
    écriture : C0 aller à la position, C5 zéro, C6 un pas (1 palette),
               C7 une impulsion moteur, CB valider la calibration (WIN),
               CC démarrer la calibration, CE changer l'adresse
    lecture  : D0 position (1 octet), D1 état (1), D4 version (2),
               DD type (1), DF numéro de série (4)
Un module neuf a l'adresse 255.

Exemples :
    py fia_modules.py --port COM6 chercher
    py fia_modules.py --port COM6 lire 3
    py fia_modules.py --port COM6 aller 3 14
    py fia_modules.py --port COM6 changer-adresse 255 7
"""

from __future__ import annotations

import argparse
import sys
import time
from typing import Callable, Dict, List, Optional, Tuple

from fia_flapflap import PiloteRTS

# --- commandes (doc. adfinis « protocol_new_modules », confirmées par les
#     noms DISP/STAT/RESET/ZERO/STEP/PULS/TEST/CTRL/POS/WIN/CALB/TYPE/ADDR/SNBR
#     présents dans Palinc_Test.exe)
DEBUT = 0xFF
ALLER = 0xC0
ZERO = 0xC5
PAS = 0xC6
IMPULSION = 0xC7
CALIB_VALIDER = 0xCB      # WIN : la palette actuelle reçoit le numéro donné
CALIB_DEBUT = 0xCC        # CALB
CHANGER_ADRESSE = 0xCE
LIRE_POSITION = 0xD0
LIRE_ETAT = 0xD1
LIRE_VERSION = 0xD4
LIRE_TYPE = 0xDD
LIRE_SERIE = 0xDF

ADRESSE_NEUVE = 255
# octets de réponse attendus par commande de lecture
LONGUEUR_REPONSE = {LIRE_POSITION: 1, LIRE_ETAT: 1, LIRE_VERSION: 2,
                    LIRE_TYPE: 1, LIRE_SERIE: 4}
# type -> nombre de palettes (01 et 02 documentés ; les autres affichés bruts)
TYPES = {1: 40, 2: 62}

MSG_PYSERIAL = "pyserial manque : installe-le avec  py -m pip install pyserial"


def trame(commande: int, adresse: int, valeur: Optional[int] = None) -> bytes:
    for nom, v in (("commande", commande), ("adresse", adresse)):
        if not 0 <= v <= 255:
            raise ValueError(f"{nom} {v} hors plage 0-255")
    octets = [DEBUT, commande, adresse]
    if valeur is not None:
        if not 0 <= valeur <= 255:
            raise ValueError(f"valeur {valeur} hors plage 0-255")
        octets.append(valeur)
    return bytes(octets)


def retirer_echo(recu: bytes, envoye: bytes) -> bytes:
    """Un adaptateur RS485 2 fils renvoie souvent ce qu'il émet (écho local),
    parfois précédé d'un octet nul dû au BREAK. On retire cet écho s'il est là."""
    if not envoye:
        return recu
    sans_nuls = recu.lstrip(b"\x00")
    if sans_nuls.startswith(envoye):
        return sans_nuls[len(envoye):]
    # début d'écho reçu, pas encore complet : rien d'exploitable pour l'instant
    # (les réponses utiles ne commencent jamais par FF : positions < 80)
    if sans_nuls and len(sans_nuls) < len(envoye) and envoye.startswith(sans_nuls):
        return b""
    return recu


def decrire_type(t: Optional[int]) -> str:
    if t is None:
        return "?"
    n = TYPES.get(t)
    return f"{t} ({n} palettes)" if n else f"{t} (inconnu)"


class BusModules:
    """Liaison série avec les modules à palettes (semi-duplex)."""

    def __init__(self, port: str, baud: int = 19200, format_serie: str = "8N2",
                 duree_break: float = 0.05, timeout: float = 0.15,
                 verbeux: bool = False,
                 journal: Optional[Callable[[str], None]] = None,
                 rts_emission: bool = True):
        try:
            import serial
        except ImportError:
            raise RuntimeError(MSG_PYSERIAL)
        fmt = format_serie.upper()
        if (len(fmt) != 3 or fmt[0] not in "78" or fmt[1] not in "EON"
                or fmt[2] not in "12"):
            raise ValueError("format série attendu du type 8N2 ou 8N1")
        self.journal = journal if journal is not None else print
        self.verbeux = verbeux
        self.timeout = timeout
        self.duree_break = duree_break
        self._break_indisponible = False
        self.ser = serial.Serial(
            port, baudrate=baud,
            bytesize={"7": serial.SEVENBITS, "8": serial.EIGHTBITS}[fmt[0]],
            parity={"E": serial.PARITY_EVEN, "O": serial.PARITY_ODD,
                    "N": serial.PARITY_NONE}[fmt[1]],
            stopbits={"1": serial.STOPBITS_ONE, "2": serial.STOPBITS_TWO}[fmt[2]],
            timeout=0.02, write_timeout=2)
        # RTS levé seulement pendant l'émission (sens d'un convertisseur
        # RS232-RS485 à commande RTS, comme Palinc_Test sans COTAPI)
        self.rts = PiloteRTS(self.ser, rts_emission,
                             self.journal if verbeux else (lambda t: None),
                             attente_car=2)
        time.sleep(0.05)
        self.ser.reset_input_buffer()

    def fermer(self) -> None:
        self.ser.close()

    def _break(self) -> None:
        if self._break_indisponible:
            return
        try:
            self.ser.break_condition = True
            time.sleep(self.duree_break)
            self.ser.break_condition = False
        except OSError as e:
            # port virtuel (tests) : pas de BREAK possible
            self._break_indisponible = True
            self.journal(f"  (BREAK non disponible sur ce port : {e})")

    def envoyer(self, data: bytes) -> None:
        self.ser.reset_input_buffer()
        if self.verbeux:
            self.journal("  -> BREAK " + " ".join(f"{b:02X}" for b in data))
        with self.rts:
            self._break()
            self.ser.write(data)

    def _lire(self, envoye: bytes, n: int) -> Optional[bytes]:
        fin = time.monotonic() + self.timeout
        buf = b""
        while time.monotonic() < fin:
            buf += self.ser.read(64)
            utile = retirer_echo(buf, envoye)
            if len(utile) >= n:
                if self.verbeux:
                    self.journal("  <- " + " ".join(f"{b:02X}" for b in utile[:n]))
                return utile[:n]
        if self.verbeux:
            self.journal("  <- (rien)" if not buf else
                         "  <- incomplet : " + " ".join(f"{b:02X}" for b in buf))
        return None

    def commande(self, cmd: int, adresse: int, valeur: Optional[int] = None) -> None:
        t = trame(cmd, adresse, valeur)
        self.envoyer(t)
        # laisse le temps à l'écho éventuel d'arriver, puis le jette
        time.sleep(len(t) * 11 / max(self.ser.baudrate, 1) + 0.01)
        self.ser.reset_input_buffer()

    def lecture(self, cmd: int, adresse: int) -> Optional[bytes]:
        t = trame(cmd, adresse)
        self.envoyer(t)
        return self._lire(t, LONGUEUR_REPONSE[cmd])

    # --- fonctions de haut niveau
    def position(self, adresse: int) -> Optional[int]:
        r = self.lecture(LIRE_POSITION, adresse)
        return r[0] if r else None

    def type(self, adresse: int) -> Optional[int]:
        r = self.lecture(LIRE_TYPE, adresse)
        return r[0] if r else None

    def serie(self, adresse: int) -> Optional[bytes]:
        return self.lecture(LIRE_SERIE, adresse)

    def version(self, adresse: int) -> Optional[bytes]:
        return self.lecture(LIRE_VERSION, adresse)

    def etat(self, adresse: int) -> Optional[int]:
        r = self.lecture(LIRE_ETAT, adresse)
        return r[0] if r else None

    def aller(self, adresse: int, position: int) -> None:
        self.commande(ALLER, adresse, position)

    def pas(self, adresse: int) -> None:
        self.commande(PAS, adresse)

    def impulsion(self, adresse: int) -> None:
        self.commande(IMPULSION, adresse)

    def zero(self, adresse: int) -> None:
        self.commande(ZERO, adresse)

    def changer_adresse(self, ancienne: int, nouvelle: int) -> None:
        self.commande(CHANGER_ADRESSE, ancienne, nouvelle)

    def calibration_debut(self, adresse: int) -> None:
        self.commande(CALIB_DEBUT, adresse)

    def calibration_valider(self, adresse: int, position: int) -> None:
        self.commande(CALIB_VALIDER, adresse, position)

    def infos(self, adresse: int) -> Dict[str, object]:
        return {"adresse": adresse, "type": self.type(adresse),
                "position": self.position(adresse), "serie": self.serie(adresse),
                "version": self.version(adresse)}

    def chercher(self, debut: int = 0, fin: int = 255,
                 arret: Optional[Callable[[], bool]] = None,
                 progression: Optional[Callable[[int], None]] = None
                 ) -> List[Tuple[int, Optional[int], Optional[int]]]:
        """Interroge chaque adresse (lecture position). -> [(adresse, position, type)]"""
        trouves = []
        for a in range(debut, fin + 1):
            if arret and arret():
                break
            if progression:
                progression(a)
            pos = self.position(a)
            if pos is not None:
                trouves.append((a, pos, self.type(a)))
        return trouves


def format_serie(s: Optional[bytes]) -> str:
    if not s:
        return "?"
    return " ".join(f"{b:02X}" for b in s) + f"  (= {int.from_bytes(s, 'little')})"


def format_version(v: Optional[bytes]) -> str:
    return " ".join(f"{b:02X}" for b in v) if v else "?"


# --------------------------------------------------------------------------
def _ouvrir(args) -> BusModules:
    try:
        return BusModules(args.port, args.baud, args.format, verbeux=args.verbeux,
                          timeout=args.timeout)
    except RuntimeError as e:
        sys.exit(str(e))


def main(argv=None) -> int:
    p = argparse.ArgumentParser(description="Programmation directe des modules à palettes "
                                            "(bus RS485, contrôleur COTAP-I retiré).",
                                formatter_class=argparse.RawDescriptionHelpFormatter,
                                epilog=__doc__)
    p.add_argument("--port", required=True)
    p.add_argument("--baud", type=int, default=19200)
    p.add_argument("--format", default="8N2", help="défaut 8N2 (comme Palinc_Test)")
    p.add_argument("--timeout", type=float, default=0.15)
    p.add_argument("-v", "--verbeux", action="store_true")
    sub = p.add_subparsers(dest="cmd", required=True)
    s = sub.add_parser("chercher")
    s.add_argument("--de", type=int, default=0)
    s.add_argument("--a", type=int, default=255)
    s = sub.add_parser("lire")
    s.add_argument("adresse", type=int)
    s = sub.add_parser("aller")
    s.add_argument("adresse", type=int)
    s.add_argument("position", type=int)
    for nom in ("pas", "impulsion", "zero"):
        s = sub.add_parser(nom)
        s.add_argument("adresse", type=int)
    s = sub.add_parser("changer-adresse")
    s.add_argument("ancienne", type=int)
    s.add_argument("nouvelle", type=int)
    args = p.parse_args(argv)

    bus = _ouvrir(args)
    try:
        if args.cmd == "chercher":
            trouves = bus.chercher(args.de, args.a,
                                   progression=lambda a: print(f"\r  {a:03d}", end="", flush=True))
            print()
            for a, pos, t in trouves:
                print(f"module {a:03d} : position {pos}, type {decrire_type(t)}")
            if not trouves:
                print("Aucun module n'a répondu (câblage A/B, contrôleur retiré ?, 30 V ?).")
                return 2
        elif args.cmd == "lire":
            i = bus.infos(args.adresse)
            if i["position"] is None and i["type"] is None:
                print(f"Le module {args.adresse} ne répond pas.")
                return 2
            print(f"module {args.adresse:03d} : position {i['position']}, type "
                  f"{decrire_type(i['type'])}, série {format_serie(i['serie'])}, "
                  f"version {format_version(i['version'])}")
        elif args.cmd == "aller":
            bus.aller(args.adresse, args.position)
        elif args.cmd == "pas":
            bus.pas(args.adresse)
        elif args.cmd == "impulsion":
            bus.impulsion(args.adresse)
        elif args.cmd == "zero":
            bus.zero(args.adresse)
        elif args.cmd == "changer-adresse":
            bus.changer_adresse(args.ancienne, args.nouvelle)
            time.sleep(0.2)
            ok = bus.position(args.nouvelle) is not None
            print(f"Adresse {args.ancienne} -> {args.nouvelle} : "
                  f"{'confirmée' if ok else 'PAS de réponse à la nouvelle adresse'}")
    except ValueError as e:
        print(f"Erreur : {e}", file=sys.stderr)
        return 1
    finally:
        bus.fermer()
    return 0


if __name__ == "__main__":
    sys.exit(main())
