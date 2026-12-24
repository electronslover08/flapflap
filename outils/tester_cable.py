#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
tester_cable.py - Essai en boucle de l'adaptateur USB-série et du câble,
câble DÉBRANCHÉ du COTAP-I. Rien n'est envoyé au tableau.

Principe : on relie ensemble l'émission (TxD) et la réception (RxD) au bout à
contrôler ; tout ce que le PC émet doit alors lui revenir.
  - sur l'adaptateur seul (DB9) : relier les broches 2 et 3 ;
  - au bout du câble (DB25, côté COTAP-I) : relier les broches 2 et 3.

Exemple :
    py outils/tester_cable.py --port COM5

Code de sortie : 0 tout est revenu, 1 rien n'est revenu, 2 retour incomplet ou faux.
"""

from __future__ import annotations

import argparse
import sys

import serial

# Tous les caractères imprimables sur 7 bits. Aucun code de contrôle (SOH, STX,
# EOT...) : même câble branché par erreur, ce n'est pas un message pour le COTAP-I.
MOTIF = bytes(range(0x20, 0x7F))


def tester(ser: serial.SerialBase, essais: int = 5) -> list[bytes]:
    """Émet MOTIF `essais` fois ; retourne ce qui est revenu à chaque fois."""
    retours = []
    for _ in range(essais):
        ser.reset_input_buffer()
        ser.write(MOTIF)
        ser.flush()
        retours.append(ser.read(len(MOTIF)))
    return retours


def verdict(retours: list[bytes]) -> tuple[int, str]:
    """Code de sortie et phrase à lire."""
    total = len(MOTIF) * len(retours)
    recus = sum(len(r) for r in retours)
    if all(r == MOTIF for r in retours):
        return 0, f"OK : {recus} caractères sur {total} sont revenus, tous justes."
    if recus == 0:
        return 1, (f"RIEN n'est revenu (0 sur {total}) : pont 2-3 absent, fil coupé, "
                   "ou adaptateur en panne.")
    return 2, f"INCOMPLET : {recus} caractères sur {total} sont revenus, ou certains sont faux."


def main() -> int:
    p = argparse.ArgumentParser(description="Essai en boucle de l'adaptateur et du câble")
    p.add_argument("--port", required=True, help="port série, ex. COM5")
    p.add_argument("--essais", type=int, default=5, help="nombre d'envois (défaut 5)")
    args = p.parse_args()
    if args.essais < 1:
        p.error("--essais doit valoir au moins 1")
    # mêmes réglages que la liaison avec le COTAP-I : 9600 bauds, 7E1, RTS levé
    with serial.serial_for_url(args.port, baudrate=9600, bytesize=serial.SEVENBITS,
                               parity=serial.PARITY_EVEN, stopbits=serial.STOPBITS_ONE,
                               timeout=1.0, write_timeout=2.0) as ser:
        ser.rts = True
        code, phrase = verdict(tester(ser, args.essais))
    print(phrase)
    return code


if __name__ == "__main__":
    sys.exit(main())
