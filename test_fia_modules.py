#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Tests de fia_modules.py avec un bus de modules à palettes simulé (pty)."""

import io
import os
import sys
import threading
import time
import unittest
from contextlib import redirect_stdout

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fia_modules as M  # noqa: E402

AVEC_VALEUR = {M.ALLER, M.CALIB_VALIDER, M.CHANGER_ADRESSE}


class BusSimule(threading.Thread):
    """Modules « nouvelle génération » simulés d'après le protocole documenté."""

    def __init__(self, fd, modules, echo=False):
        super().__init__(daemon=True)
        self.fd = fd
        self.echo = echo
        # adresse -> dict(pos, type, serie)
        self.modules = {a: dict(m) for a, m in modules.items()}
        self.calib = {}
        self.stop = False

    def run(self):
        buf = b""
        while not self.stop:
            try:
                data = os.read(self.fd, 256)
            except OSError:
                return
            if self.echo:
                os.write(self.fd, b"\x00" + data)    # octet nul du BREAK + écho
            buf += data
            while True:
                i = buf.find(b"\xff")
                if i < 0 or len(buf) < i + 3:
                    buf = buf[i:] if i >= 0 else b""
                    break
                cmd, adr = buf[i + 1], buf[i + 2]
                n = 4 if cmd in AVEC_VALEUR else 3
                if len(buf) < i + n:
                    break
                val = buf[i + 3] if n == 4 else None
                buf = buf[i + n:]
                self.traiter(cmd, adr, val)

    def traiter(self, cmd, adr, val):
        m = self.modules.get(adr)
        if m is None:
            return
        nb = M.TYPES.get(m["type"], 40)
        rep = None
        if cmd == M.LIRE_POSITION:
            rep = bytes([m["pos"]])
        elif cmd == M.LIRE_TYPE:
            rep = bytes([m["type"]])
        elif cmd == M.LIRE_SERIE:
            rep = m["serie"]
        elif cmd == M.LIRE_VERSION:
            rep = b"\x01\x07"
        elif cmd == M.ALLER:
            m["pos"] = val % nb
        elif cmd == M.PAS:
            m["pos"] = (m["pos"] + 1) % nb
        elif cmd == M.ZERO:
            m["pos"] = 0
        elif cmd == M.CHANGER_ADRESSE:
            self.modules[val] = self.modules.pop(adr)
        elif cmd == M.CALIB_DEBUT:
            self.calib[adr] = True
        elif cmd == M.CALIB_VALIDER and self.calib.pop(adr, False):
            m["pos"] = val
        if rep is not None:
            time.sleep(0.002)
            os.write(self.fd, rep)


@unittest.skipUnless(hasattr(os, "openpty"), "pty indisponible (Windows)")
class TestBus(unittest.TestCase):
    def setUp(self):
        import tty
        self.maitre, self.esclave = os.openpty()
        tty.setraw(self.maitre)
        tty.setraw(self.esclave)
        self.port = os.ttyname(self.esclave)
        self.sim = None

    def tearDown(self):
        if self.sim:
            self.sim.stop = True
        os.close(self.maitre)
        os.close(self.esclave)

    def demarrer(self, echo=False):
        self.sim = BusSimule(self.maitre, {
            0: dict(pos=14, type=1, serie=b"\x01\x88\x3f\x00"),
            1: dict(pos=1, type=2, serie=b"\x02\x00\x00\x00"),
            255: dict(pos=0, type=2, serie=b"\x09\x00\x00\x00"),
        }, echo=echo)
        self.sim.start()
        return M.BusModules(self.port, journal=lambda t: None, timeout=0.1)

    def verifier_bus(self, bus):
        self.assertEqual(bus.position(0), 14)
        self.assertEqual(bus.type(1), 2)
        self.assertEqual(bus.serie(0), b"\x01\x88\x3f\x00")
        self.assertEqual(bus.version(1), b"\x01\x07")
        self.assertIsNone(bus.position(7))                  # absent
        bus.aller(1, 30)
        self.assertEqual(bus.position(1), 30)
        bus.pas(1)
        self.assertEqual(bus.position(1), 31)
        bus.zero(1)
        self.assertEqual(bus.position(1), 0)
        bus.changer_adresse(255, 9)
        self.assertIsNone(bus.position(255))
        self.assertEqual(bus.type(9), 2)
        bus.calibration_debut(9)
        bus.calibration_valider(9, 5)
        self.assertEqual(bus.position(9), 5)

    def test_bus_sans_echo(self):
        bus = self.demarrer()
        try:
            self.verifier_bus(bus)
        finally:
            bus.fermer()

    def test_bus_avec_echo(self):
        bus = self.demarrer(echo=True)
        try:
            self.verifier_bus(bus)
        finally:
            bus.fermer()

    def test_chercher(self):
        bus = self.demarrer(echo=True)
        try:
            trouves = bus.chercher(0, 3)
        finally:
            bus.fermer()
        self.assertEqual(trouves, [(0, 14, 1), (1, 1, 2)])

    def test_cli(self):
        self.demarrer().fermer()
        out = io.StringIO()
        with redirect_stdout(out):
            code = M.main(["--port", self.port, "--timeout", "0.1", "lire", "0"])
        self.assertEqual(code, 0, out.getvalue())
        self.assertIn("position 14, type 1 (40 palettes)", out.getvalue())


class TestTrames(unittest.TestCase):
    def test_trames(self):
        self.assertEqual(M.trame(M.ALLER, 29, 20), b"\xff\xc0\x1d\x14")   # exemple doc
        self.assertEqual(M.trame(M.LIRE_POSITION, 29), b"\xff\xd0\x1d")
        self.assertEqual(M.trame(M.CHANGER_ADRESSE, 29, 30), b"\xff\xce\x1d\x1e")
        with self.assertRaises(ValueError):
            M.trame(M.ALLER, 256, 0)

    def test_echo(self):
        t = b"\xff\xd0\x03"
        self.assertEqual(M.retirer_echo(t + b"\x05", t), b"\x05")
        self.assertEqual(M.retirer_echo(b"\x00" + t + b"\x00", t), b"\x00")  # pos 0
        self.assertEqual(M.retirer_echo(b"\x00", t), b"\x00")                # pas d'écho
        self.assertEqual(M.retirer_echo(b"\xff\xd0", t), b"")                # écho partiel
        self.assertEqual(M.decrire_type(2), "2 (62 palettes)")
        self.assertEqual(M.decrire_type(None), "?")


if __name__ == "__main__":
    unittest.main(verbosity=2)
