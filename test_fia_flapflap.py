#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Tests de fia_flapflap.py : codage, trames, analyse, et un essai de bout en
bout sur un port série virtuel (pty, Linux/macOS) avec un COTAP-I simulé."""

import io
import os
import sys
import threading
import time
import unittest
from contextlib import redirect_stderr, redirect_stdout

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fia_flapflap as F  # noqa: E402


class TestCodage(unittest.TestCase):
    def test_tables_feuilles_omega(self):
        # 3024-536C (heures) : pos 0 'A', 26 '[', 27 '-', 28 '1', 37 '0', 38 '.', 39 neutre
        self.assertEqual(F.code_palette(40, 0), "A")
        self.assertEqual(F.code_palette(40, 23), "X")
        self.assertEqual(F.code_palette(40, 26), "[")
        self.assertEqual(F.code_palette(40, 27), "-")
        self.assertEqual(F.code_palette(40, 28), "1")
        self.assertEqual(F.code_palette(40, 37), "0")
        self.assertEqual(F.code_palette(40, 38), ".")
        self.assertEqual(F.code_palette(40, 39), " ")
        # 3024-537C (minutes) : pos 0 '!', 29 '>', 30 'A', 60 '_', 61 neutre
        self.assertEqual(F.code_palette(62, 0), "!")
        self.assertEqual(F.code_palette(62, 29), ">")
        self.assertEqual(F.code_palette(62, 30), "A")
        self.assertEqual(F.code_palette(62, 60), "_")
        self.assertEqual(F.code_palette(62, 61), " ")
        self.assertNotIn("?", F.CODES_62)
        self.assertNotIn("@", F.CODES_62)

    def test_minutes(self):
        # feuille 3024-537C : 31 -> pos 0 '!', 59 -> pos 28 '=', 00 -> pos 30 'A', 30 -> pos 60 '_'
        cas = {31: "!", 59: "=", 0: "A", 5: "F", 30: "_", 52: "6"}
        for m, code in cas.items():
            self.assertEqual(F.code_palette(62, F.position_minute(m)), code, m)
        for m in range(60):
            self.assertEqual(F.minute_depuis_position(F.position_minute(m)), m)
        with self.assertRaises(ValueError):
            F.position_minute(60)

    def test_codes_tous_imprimables(self):
        for c in F.CODES_40 + F.CODES_62:
            self.assertTrue(0x20 <= ord(c) <= 0x5F, repr(c))

    def test_resolution_textes(self):
        dest = F.CHAMPS_PAR_CLE["destination"]
        self.assertEqual(F.resoudre_valeur(dest, "lausanne"), 26)
        self.assertEqual(F.resoudre_valeur(dest, "Geneve"), 13)      # exact sans accent
        self.assertEqual(F.resoudre_valeur(dest, "zurich hb"), 37)
        self.assertEqual(F.resoudre_valeur(dest, "#40"), 40)
        self.assertEqual(F.resoudre_valeur(dest, None), 61)
        self.assertEqual(F.resoudre_valeur(dest, "vide"), 61)
        with self.assertRaises(ValueError):
            F.resoudre_valeur(dest, "Zürich")                         # ambigu
        with self.assertRaises(ValueError):
            F.resoudre_valeur(dest, "Tombouctou")
        with self.assertRaises(ValueError):
            F.resoudre_valeur(dest, "#62")
        h = F.CHAMPS_PAR_CLE["heure"]
        self.assertEqual(F.resoudre_valeur(h, "7"), 7)
        with self.assertRaises(ValueError):
            F.resoudre_valeur(h, "24")
        with self.assertRaises(ValueError):
            F.resoudre_valeur(h, "sept")

    def test_config_r4(self):
        self.assertEqual(F.CONFIG_R4_ATTENDUE, "46466666")

    def test_module_absent(self):
        dest = F.CHAMPS_PAR_CLE["destination"]
        self.assertEqual(F.resoudre_valeur(dest, "@"), F.POSITION_ABSENTE)
        self.assertEqual(F.resoudre_valeur(dest, "absent"), F.POSITION_ABSENTE)
        pos = [7, F.position_minute(5), 39, 61, 61, 61, 61, F.POSITION_ABSENTE]
        self.assertEqual(F.codes_face(pos), "HF     @")
        self.assertEqual(F.texte_position(dest, F.POSITION_ABSENTE), "(module absent)")
        F.message_affichage(20, [F.codes_face(pos)])          # '@' autorisé

    def test_categories_logos(self):
        cat = F.CHAMPS_PAR_CLE["categorie"]
        attendus = {"EC": 3, "IC": 4, "ICE": 5, "TGV": 6, "RX": 13, "CIS": 15,
                    "IR": 19, "EN": 25, "Direct": 17}
        for texte, pos in attendus.items():
            self.assertEqual(F.resoudre_valeur(cat, texte), pos, texte)
        self.assertEqual(cat.textes[14], "RX \U0001F441")
        self.assertEqual(F.resoudre_valeur(cat, "direct \U0001F441"), 18)
        self.assertEqual(F.resoudre_valeur(cat, "schnellzug \U0001F441"), 44)
        self.assertFalse(any("logo" in t or t.endswith(" v") for t in cat.textes.values()))

    def test_alertes(self):
        a = F.alertes_etat(["S0", "S1", "S3", "S4"], ["S0D", "S1A", "S3P", "S4F"])
        self.assertTrue(any("vers le BAS" in x for x in a))
        self.assertTrue(any("parité" in x for x in a))
        self.assertTrue(any("MSB" in x for x in a))
        self.assertEqual(len([x for x in a if "vers le BAS" in x]), 1)   # sans doublon
        self.assertEqual(F.alertes_etat(["S0", "S1"], ["S0@", "S1@"]), [])
        self.assertEqual(F.ADRESSE_DEFAUT, 20)

    def test_une_seule_face(self):
        # tableau de Sierre : une seule face, plus aucune logique de face 2
        for nom in ("faces_pour", "MODES_FACE2", "mode_face2_conseille", "AIDE_FACE2"):
            self.assertFalse(hasattr(F, nom), nom)
        # '@' (module absent) est un code autorisé
        self.assertEqual(F.message_affichage(10, ["HF     @"]),
                         b"\x01\x12010\x02\x0cHF     @\x04")
        # deux lignes : la deuxième n'est ni lue ni citée (29.12.2026)
        qs, reps = ["S0", "R1", "R2", "R3", "R4"], ["S0H", "00000000", "U]&*:+2.", "U]&*:+2.", "46466666"]
        deux = ["S0H", "00000000\n11111111", "U]&*:+2.\n````````", "U]&*:+2.\n        ", "46466666\n46466666"]
        lignes = F.formater_reponses(qs, deux)
        self.assertEqual(lignes, F.formater_reponses(qs, reps))
        self.assertNotIn("face", "\n".join(lignes).lower())
        # AD, toujours levé à Sierre, n'est plus signalé ; les autres bits restent
        self.assertEqual(lignes[0], "  S0 = 'H' : OK")
        self.assertIn("PF", F.formater_reponses(["S0"], ["S0J"])[0])


class TestTrames(unittest.TestCase):
    def test_message_affichage(self):
        pos = [14, F.position_minute(32), 39, 17, 15, 61, 22, 26]
        face = F.codes_face(pos)
        self.assertEqual(face, 'O" 20 7;')
        t = F.message_affichage(10, [face, face])
        self.assertEqual(t, b'\x01\x12010\x02\x0cO" 20 7;\nO" 20 7;\x04')

    def test_refus_codes_controle(self):
        with self.assertRaises(ValueError):
            F.message_affichage(10, ["\x01\x02\x03\x04\x05\x06\x07\x08"])
        with self.assertRaises(ValueError):
            F.message_affichage(256, ["        "])

    def test_reponse_valide(self):
        v = F.reponse_valide
        self.assertTrue(v("S0", "S0@"))
        self.assertFalse(v("S0", "S0"))              # caractère d'état perdu
        self.assertFalse(v("S0", "S1@"))             # réponse d'une autre question
        self.assertTrue(v("R4", "46466666"))
        self.assertTrue(v("R4", "46466666\n@@@@@@@@"))
        self.assertFalse(v("R4", "4646666", 8))
        self.assertTrue(v("R1", "22222222\n22222222"))   # vrai tableau, avant le 1er affichage
        self.assertFalse(v("R1", "00000003"))
        self.assertTrue(v("R2", "U]&*:+2.\n````````"))   # vrai tableau, 24.12.2026
        self.assertTrue(v("R3", "ABC`EFG}"))             # code inattendu : montré, pas refusé
        self.assertFalse(v("R3", "ABC\x7fEFGH"))
        # deuxième ligne : son contenu ne compte pas, sa longueur oui (octet perdu)
        self.assertTrue(v("R1", "00000000\n\x01~zz````"))
        self.assertFalse(v("R1", "00000000\n1111111"))
        self.assertTrue(v("R2", 'O" 20 7;', 8))
        self.assertFalse(v("R2", 'O" 20 7', 8))
        self.assertFalse(v("R2", "O\x01 20 7;"))
        self.assertFalse(v("R3", ""))

    def test_relecture_du_vrai_tableau(self):
        """24.12.2026 à 20:28 : envoyé « U]Z*:+2. », relu « U]&*:+2. »."""
        brut = b"\x01\x12020\x02U]&*:+2.\n````````\n\x04"
        _, reps = F.analyser_reponse(brut)
        self.assertTrue(F.reponse_valide("R2", reps[0]))
        ligne = F.lignes_readback(reps[0], "R2")[0]
        self.assertEqual([F.position_depuis_code(c.positions, x) for c, x in zip(F.CHAMPS, ligne)],
                         [20, 58, 25, 9, 25, 10, 17, 13])
        self.assertEqual(F.position_depuis_code(40, "'"), 26)
        self.assertEqual(F.position_depuis_code(62, "&"), 5)
        txt = "\n".join(F.formater_reponses(["R2", "R1"], [reps[0], "00000000\n11111111"]))
        self.assertNotIn("code inconnu", txt)
        self.assertNotIn("face", txt.lower())
        self.assertIn("(aucun module relu)", "\n".join(F.formater_reponses(["R2"], ["````````"])))
        self.assertIn("pas relu", "\n".join(F.formater_reponses(["R2"], ["U]&`:+2."])))
        self.assertIn("2 = pas encore contrôlée", "\n".join(F.formater_reponses(["R1"], ["22222222"])))

    def test_message_questions(self):
        self.assertEqual(F.message_questions(85, "S0R4"), b"\x01\x12085\x13S0R4\x04")

    def test_analyse_reponse(self):
        brut = b"\x01\x12010\x02S0@\x02S1@\x0200000000\n00000000\x04\x04"
        adr, reps = F.analyser_reponse(brut)
        self.assertEqual(adr, "010")
        self.assertEqual(reps, ["S0@", "S1@", "00000000\n00000000"])
        # mode M0 : NL avant SOH et avant chaque STX
        adr, reps = F.analyser_reponse(b"\n\x01\x12010\n\x02S0B\n\x02S1@\x04")
        self.assertEqual(reps, ["S0B", "S1@"])
        self.assertEqual(F.analyser_reponse(b""), (None, []))

    def test_decodeurs(self):
        self.assertEqual(F.decoder_s0("@"), ["OK"])
        self.assertTrue(any("LC" in m for m in F.decoder_s0("D")))
        self.assertTrue(any("PF" in m for m in F.decoder_s0("B")))
        self.assertEqual(len(F.decoder_s0("_")), 5)
        self.assertTrue(any("PE" in m for m in F.decoder_s1("A")))
        self.assertTrue(any("cyclique" in m for m in F.decoder_s4("A")))


class FauxPort:
    """Enregistre la chronologie des actions sur un port série."""

    def __init__(self, baud=9600, bytesize=7, parity="E", stopbits=1):
        self.baudrate, self.bytesize, self.parity, self.stopbits = baud, bytesize, parity, stopbits
        self.evts = []
        # perf_counter : time.monotonic() n'avance que par pas de 15,6 ms sous
        # Windows avant Python 3.13 (GetTickCount64), trop grossier ici
        self.t0 = time.perf_counter()
        self._rts = None

    def _ev(self, *e):
        self.evts.append((round(time.perf_counter() - self.t0, 4),) + e)

    @property
    def rts(self):
        return self._rts

    @rts.setter
    def rts(self, v):
        self._rts = v
        self._ev("rts", v)

    @property
    def dtr(self):
        return True

    @dtr.setter
    def dtr(self, v):
        self._ev("dtr", v)

    def write(self, d):
        self._ev("write", bytes(d))

    def flush(self):
        self._ev("flush")


class TestRTS(unittest.TestCase):
    def test_rts_leve_seulement_pendant_emission(self):
        port = FauxPort()
        pilote = F.PiloteRTS(port, True, lambda t: None)
        self.assertIs(port.rts, False)                     # repos : RTS bas
        with pilote:
            port.write(b"abc")
        noms = [e[1] for e in port.evts]
        self.assertEqual(noms, ["dtr", "rts", "rts", "write", "flush", "rts"])
        self.assertEqual([e[2] for e in port.evts if e[1] == "rts"], [False, True, False])
        # RTS rabaissé au moins 16 caractères (7E1 à 9600 : 16 x 1,04 ms) après flush
        t_flush = [e[0] for e in port.evts if e[1] == "flush"][0]
        self.assertGreaterEqual(port.evts[-1][0] - t_flush, 16 * 10 / 9600 - 0.001)
        self.assertAlmostEqual(F.duree_caractere(port), 10 / 9600)

    def test_rts_fixe(self):
        port = FauxPort()
        with F.PiloteRTS(port, False, lambda t: None):
            port.write(b"x")
        self.assertEqual([e[2] for e in port.evts if e[1] == "rts"], [True])

    def test_rts_court_pour_bus_modules(self):
        port = FauxPort(19200, 8, "N", 2)
        with F.PiloteRTS(port, True, lambda t: None, attente_car=2):
            port.write(b"\xff\xd0\x03")
        t_flush = [e[0] for e in port.evts if e[1] == "flush"][0]
        self.assertLess(port.evts[-1][0] - t_flush, 0.005)  # 2 x 0,57 ms << 16 car.


class CotapiSimule(threading.Thread):
    """COTAP-I simulé : répond aux questions S0..S4 / R1..R4 et mémorise
    l'affichage, selon la doc 0100.054.03.

    L'image est écrite à partir d'un curseur qui persiste d'un message à
    l'autre (§2.3) : seuls HOME, ERP et l'initialisation le ramènent au début
    (§2.6). Après la 8e palette, les codes vont dans la colonne fictive
    invisible : c'est ce qui empêchait le 2e affichage sans ERP."""

    def __init__(self, fd, adresse=10, test_local=False, faces=2, echo=False, pertes=0):
        super().__init__(daemon=True)
        # pertes : les `pertes` premières réponses perdent leur dernier caractère
        # utile (caractère perdu sur la ligne), comme constaté le 26.10.2026
        self.pertes = pertes
        self.fd = fd
        self.echo = echo            # simule l'écho local d'un adaptateur RS485 2 fils
        self.questions = 0
        self.faces = faces
        self.adresse = f"{adresse:03d}"
        self.memoire = [[" "] * 8 for _ in range(faces)]
        self.ligne = self.col = 0           # curseur (« STX HOME » à l'initialisation)
        self.recus = []
        self.s0 = "B"  # power fail après mise sous tension
        self.test_local = test_local
        self.stop = False

    @property
    def affiche(self):
        return ["".join(l) for l in self.memoire]

    @affiche.setter
    def affiche(self, lignes):
        self.memoire = [list(l.ljust(8)[:8]) for l in lignes]

    def ecrire_image(self, octets):
        for b in octets:
            if b == 0x08:                               # HOME
                self.ligne = self.col = 0
            elif b == 0x0C:                             # ERP : efface + HOME
                self.memoire = [[" "] * 8 for _ in self.memoire]
                self.ligne = self.col = 0
            elif b == 0x0A:                             # NL
                self.ligne += 1
                self.col = 0
            elif b == 0x0D:                             # CR
                self.col = 0
            elif b >= 0x20:
                if self.ligne < len(self.memoire) and self.col < 8:
                    self.memoire[self.ligne][self.col] = chr(b)
                self.col = min(self.col + 1, 8)         # 8 = colonne fictive

    def run(self):
        buf = b""
        while not self.stop:
            try:
                data = os.read(self.fd, 1024)
            except OSError:
                return
            if self.echo:
                os.write(self.fd, data)
            buf += data
            while b"\x04" in buf and b"\x01" in buf:
                debut = buf.index(b"\x01")
                fin = buf.index(b"\x04", debut)
                msg, buf = buf[debut:fin + 1], buf[fin + 1:]
                self.traiter(msg)

    def traiter(self, msg):
        self.recus.append(msg)
        corps = msg[1:-1]
        if corps[:1] != b"\x12" or corps[1:4].decode() != self.adresse:
            return  # pas pour nous
        bloc = corps[4:]
        if bloc[:1] == b"\x02":                     # affichage
            if not self.test_local:                 # mode TEST : bloc STX ignoré
                self.ecrire_image(bloc[1:])
            return
        if bloc[:1] == b"\x13":                     # questions
            self.questions += 1
            q = bloc[1:].decode()
            reps = []
            for i in range(0, len(q), 2):
                x = q[i:i + 2]
                s0 = "D" if self.test_local else self.s0
                if x == "S0":
                    reps.append("S0" + s0)
                    self.s0 = "@"
                elif x in ("S1", "S2", "S3"):
                    reps.append(x + "@")
                elif x == "S4":
                    reps.append("S4A")
                elif x == "R4":
                    reps.append("\n".join(["46466666"] * self.faces))
                elif x in ("R2", "R3"):
                    reps.append("\n".join(self.affiche))
                elif x == "R1":
                    reps.append("\n".join(["00000000"] * self.faces))
            if not reps:                            # commandes seules : pas de réponse
                return
            rep = b"\x01\x12" + self.adresse.encode()
            for r in reps:
                rep += b"\x02" + r.encode()
            if self.pertes > 0:
                self.pertes -= 1
                rep = rep[:-1]
            rep += b"\x04\x04"     # fin de réponse, puis EOT de fin d'adressage (§3.2.4)
            os.write(self.fd, rep)


@unittest.skipUnless(hasattr(os, "openpty"), "pty indisponible (Windows)")
class TestBoutEnBout(unittest.TestCase):
    def setUp(self):
        import tty
        self.maitre, esclave = os.openpty()
        tty.setraw(self.maitre)
        tty.setraw(esclave)
        self.port = os.ttyname(esclave)
        self.esclave = esclave

    def tearDown(self):
        os.close(self.maitre)
        os.close(self.esclave)

    def lancer(self, sim, *argv):
        # compte les BREAK (indétectables sur un pty) sans attendre 2 s
        self.breaks = []
        original = F.Liaison.envoyer_break

        def compter(lien, attente=0.3):
            self.breaks.append(attente)
            original(lien, attente=0.01)
        F.Liaison.envoyer_break = compter
        self.addCleanup(setattr, F.Liaison, "envoyer_break", original)
        sim.start()
        out = io.StringIO()
        with redirect_stdout(out):
            code = F.main(["--port", self.port, "--timeout", "0.5", *argv])
        time.sleep(0.3)  # laisse le simulateur traiter le dernier message
        sim.stop = True
        return code, out.getvalue()

    def test_afficher(self):
        sim = CotapiSimule(self.maitre, adresse=10)
        code, out = self.lancer(sim, "--adresse", "010", "--relecture", "afficher",
                                "--depart", "14:32", "--categorie", "Direct", "--via1", "Sion",
                                "--via2", "Martigny", "--destination", "Lausanne")
        self.assertEqual(code, 0, out)
        # une face par défaut : la 2e ligne du contrôleur (2 faces) reste neutre
        self.assertEqual(sim.affiche, ['O" 20 7;', "        "])
        # avec --relecture, le S0 précède le message d'affichage
        self.assertEqual([m[5:] for m in sim.recus[:3]],
                         [b"\x13M2\x04", b"\x13S0\x04", b"\x13S1\x04"])
        self.assertIn(b"\x02\x0cO\" 20 7;\x04", sim.recus[3])
        self.assertIn("PF", out)  # premier S0 = power fail signalé
        self.assertEqual(self.breaks, [])

    def test_defaut_envoi_seul_sans_break(self):
        sim = CotapiSimule(self.maitre, adresse=20)
        code, out = self.lancer(sim, "afficher", "--depart", "7:05", "--categorie", "EC")
        self.assertEqual(code, 0, out)
        self.assertEqual(sim.questions, 0)
        self.assertEqual(sim.affiche[0], "HF $    ")   # retard neutre, puis EC = $
        self.assertEqual(self.breaks, [])                # plus de BREAK par défaut

    def test_break_avant_sur_demande(self):
        sim = CotapiSimule(self.maitre, adresse=20)
        code, out = self.lancer(sim, "afficher", "--depart", "7:05", "--break-avant")
        self.assertEqual(code, 0, out)
        self.assertEqual(self.breaks, [F.DELAI_APRES_BREAK_S])

    def test_ancienne_option_sans_break(self):
        sim = CotapiSimule(self.maitre, adresse=20)
        code, out = self.lancer(sim, "afficher", "--depart", "7:05", "--sans-break")
        self.assertEqual(code, 0, out)                   # acceptée, sans effet
        self.assertEqual(self.breaks, [])

    def test_affichages_successifs(self):
        """Régression (essais du 26.10.2026) : seul le 1er message après la mise
        sous tension s'affichait. Le curseur du contrôleur n'est pas remis au
        début par EOT ; ERP en tête de chaque message le remet au début."""
        sim = CotapiSimule(self.maitre, adresse=20, faces=1)
        sim.start()
        self.addCleanup(setattr, sim, "stop", True)
        lien = F.Liaison(self.port, 9600, "7E1", timeout=0.3, verbeux=False)
        self.addCleanup(lien.fermer)
        vus = []
        for h, m in (("7", "05"), ("14", "32"), ("9", "10")):
            pos = [F.resoudre_valeur(c, v) for c, v in zip(F.CHAMPS, [h, m] + [None] * 6)]
            face = F.codes_face(pos)
            lien.envoyer(F.message_affichage(20, [face]))
            time.sleep(0.2)
            self.assertEqual(sim.affiche, [face])
            vus.append(face)
        self.assertEqual(vus[:2], ["HF      ", 'O"      '])
        self.assertEqual(len(set(vus)), 3)
        # ancienne trame, sans ERP : le curseur est après la 8e palette, le
        # texte part dans la colonne fictive -> rien ne change (défaut constaté)
        lien.envoyer(b"\x01\x12020\x02HF      \x04")
        time.sleep(0.2)
        self.assertEqual(sim.affiche, [vus[-1]])

    def test_brut_une_face(self):
        sim = CotapiSimule(self.maitre, adresse=10, faces=1)
        code, out = self.lancer(sim, "--adresse", "10", "brut", "HF     @")
        self.assertEqual(code, 0, out)
        self.assertEqual(sim.affiche, ["HF     @"])

    def test_infos_relecture(self):
        sim = CotapiSimule(self.maitre, adresse=10)
        sim.affiche = ['O" 20 7;', 'O" 20 7;']
        code, txt = self.lancer(sim, "--adresse", "10", "infos")
        self.assertEqual(code, 0, txt)
        self.assertIn("« 46466666 »", txt)
        self.assertIn("Lausanne", txt)
        self.assertIn("pos 14 : 14.", txt)
        self.assertIn("pos 1 : 32", txt)

    def test_echo_adaptateur_ignore(self):
        sim = CotapiSimule(self.maitre, adresse=20, echo=True)
        code, out = self.lancer(sim, "infos")           # adresse par défaut = 20
        self.assertEqual(code, 0, out)
        self.assertIn("« 46466666 »", out)
        self.assertIn("S0 = 'B'", out)

    def test_envoi_seul_sans_question(self):
        sim = CotapiSimule(self.maitre, adresse=20)
        code, out = self.lancer(sim, "afficher", "--depart", "7:05", "--verifier")
        self.assertEqual(code, 0, out)
        self.assertEqual(sim.questions, 0)
        self.assertEqual(sim.affiche[0], "HF      ")
        self.assertEqual(len(sim.recus), 1)

    def test_questions_une_par_message_avec_reprise(self):
        """Réponses parfois incomplètes (26.10.2026) : chaque question part
        seule, une réponse tronquée est redemandée."""
        sim = CotapiSimule(self.maitre, adresse=20, faces=1, pertes=2)
        sim.affiche = ['O" 20 7;']
        sim.start()
        self.addCleanup(setattr, sim, "stop", True)
        lien = F.Liaison(self.port, 9600, "7E1", timeout=0.3, verbeux=False)
        self.addCleanup(lien.fermer)
        adr, reps, brut = lien.questionner(20, "M2S0S1S2S3S4R4R3R2R1")
        self.assertEqual(adr, "020")
        # S0 perdu 2 fois : le 1er S0 a déjà remis PF à zéro côté tableau (§3.3.3)
        self.assertEqual(reps, ["S0@", "S1@", "S2@", "S3@", "S4A", "46466666",
                                'O" 20 7;', 'O" 20 7;', "00000000"])
        # 1 message de commandes + 9 questions + 2 reprises
        self.assertEqual(sim.questions, 12)
        self.assertEqual(sim.recus[0], b"\x01\x12020\x13M2\x04")
        self.assertEqual(sim.recus[1], b"\x01\x12020\x13S0\x04")

    def test_question_sans_reponse_valide(self):
        sim = CotapiSimule(self.maitre, adresse=20, faces=1, pertes=5)
        sim.start()
        self.addCleanup(setattr, sim, "stop", True)
        lien = F.Liaison(self.port, 9600, "7E1", timeout=0.2, verbeux=False)
        self.addCleanup(lien.fermer)
        _, reps, brut = lien.questionner(20, "S0S1")
        self.assertEqual(reps, ["", "S1@"])          # 3 essais ratés, puis réponse
        self.assertTrue(brut)
        txt = "\n".join(F.formater_reponses(["S0", "S1"], reps))
        self.assertIn("S0 : pas de réponse complète", txt)

    def test_premiere_reponse_r_confirmee(self):
        """1re réponse R d'une longueur autre que 8 : acceptée seulement si une
        2e lecture donne la même chose (sinon un caractère perdu passerait)."""
        sim = CotapiSimule(self.maitre, adresse=20, faces=1, pertes=1)
        sim.start()
        self.addCleanup(setattr, sim, "stop", True)
        lien = F.Liaison(self.port, 9600, "7E1", timeout=0.3, verbeux=False)
        self.addCleanup(lien.fermer)
        _, reps, _ = lien.questionner(20, "R4R1")
        self.assertEqual(reps, ["46466666", "00000000"])   # « 4646666 » rejeté

    def test_adresse_muette_un_seul_essai(self):
        sim = CotapiSimule(self.maitre, adresse=20)
        sim.start()
        self.addCleanup(setattr, sim, "stop", True)
        lien = F.Liaison(self.port, 9600, "7E1", timeout=0.1, verbeux=False)
        self.addCleanup(lien.fermer)
        t0 = time.monotonic()
        _, reps, brut = lien.questionner(21, "S0S1R4")
        self.assertEqual((reps, brut), (["", "", ""], b""))
        self.assertLess(time.monotonic() - t0, 0.8)   # pas de 3 x 3 essais

    def test_reinit(self):
        sim = CotapiSimule(self.maitre, adresse=20)
        code, out = self.lancer(sim, "reinit")
        self.assertEqual(code, 0, out)
        self.assertIn("BREAK envoyé", out)

    def test_mode_test_local_signale(self):
        sim = CotapiSimule(self.maitre, adresse=10, test_local=True)
        code, out = self.lancer(sim, "--adresse", "10", "--relecture", "afficher",
                                "--depart", "7:05")
        self.assertEqual(code, 0)
        self.assertIn("interrupteur vers le BAS", out)
        self.assertEqual(sim.affiche, ["        ", "        "])

    def test_mauvaise_adresse_pas_de_reponse(self):
        sim = CotapiSimule(self.maitre, adresse=10)
        code, out = self.lancer(sim, "--adresse", "11", "infos")
        self.assertEqual(code, 2)
        self.assertIn("Aucune réponse", out)

    def test_chercher(self):
        sim = CotapiSimule(self.maitre, adresse=21)
        sim.start()
        out = io.StringIO()
        t0 = time.monotonic()
        with redirect_stdout(out):
            code = F.main(["--port", self.port, "--timeout", "0.05", "chercher",
                           "--de", "15", "--a", "25"])
        sim.stop = True
        self.assertEqual(code, 0, out.getvalue())
        self.assertIn("adresse 021", out.getvalue())
        self.assertLess(time.monotonic() - t0, 5)


class TestCli(unittest.TestCase):
    def test_dry_run_sans_port(self):
        out = io.StringIO()
        with redirect_stdout(out):
            code = F.main(["--adresse", "10", "--dry-run", "afficher", "--depart", "7:05",
                           "--destination", "Brig"])
        self.assertEqual(code, 0)
        self.assertIn("01 12 30 31 30 02 0C 48 46 20 20 20 20 20 2F 04", out.getvalue())
        self.assertIn("<STX><ERP>HF", out.getvalue())

    def test_liste(self):
        out = io.StringIO()
        with redirect_stdout(out):
            self.assertEqual(F.main(["liste", "heure"]), 0)
        self.assertIn("#14  code 'O' (0x4F)  14.", out.getvalue())

    def test_option_face2_retiree(self):
        for argv in (["--dry-run", "afficher", "--depart", "7:05", "--face2", "absente"],
                     ["--dry-run", "effacer", "--face2", "copie"],
                     ["--dry-run", "brut", "HF      ", "@@@@@@@@"]):
            with self.assertRaises(SystemExit) as cm, redirect_stderr(io.StringIO()):
                F.main(argv)
            self.assertEqual(cm.exception.code, 2, argv)        # refusée par argparse


if __name__ == "__main__":
    unittest.main(verbosity=2)
