#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Tests de l'interface fia_gui.py, pilotée automatiquement.

- TestRendu : sans affichage.
- TestInterface : fenêtre réelle, liaison série remplacée par un faux lien ;
  nécessite un affichage (bureau Windows, ou Xvfb), pas de pty.
- TestTableau, TestModules : branchées sur un COTAP-I simulé ou sur un bus de
  modules simulé (ports série virtuels pty) ; sautées sous Windows (pas de pty)."""

import json
import os
import shutil
import sys
import tempfile
import time
import tkinter as tk
import tkinter.font as tkfont
import unittest
from types import SimpleNamespace

try:
    import tty          # absent sous Windows (pas de pty) : tests sautés
except ImportError:
    tty = None

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fia_gui as G  # noqa: E402
from test_fia_flapflap import CotapiSimule  # noqa: E402
from test_fia_modules import BusSimule  # noqa: E402


def affichage_disponible() -> bool:
    try:
        tk.Tk().destroy()
        return True
    except tk.TclError:
        return False


AFFICHAGE = affichage_disponible()


def attendre(app, condition, delai=10.0):
    fin = time.monotonic() + delai
    while time.monotonic() < fin:
        app.update()
        if condition():
            return True
        time.sleep(0.02)
    return False


def journal(app):
    return app.journal_txt.get("1.0", "end")


def choisir(app, cle, valeur):
    """Choisit une palette comme la liste déroulante (valeur au format de
    F.resoudre_valeur : « 14 », « Lausanne », « #22 », None = neutre, « @ »)."""
    app.selecteurs[cle].choisir(G.F.resoudre_valeur(G.F.CHAMPS_PAR_CLE[cle], valeur))


class TestRendu(unittest.TestCase):
    """Disposition (page 2) et rendu des catégories (page 3) de la liste SER."""

    def test_disposition_conforme_ser(self):
        d = G.DISPOSITION
        # colonne de droite alignée : catégorie, remarque, destination
        self.assertEqual({d[k][1] for k in ("categorie", "remarque", "destination")},
                         {G.X_DROITE})
        # ligne 1 : heure + minute + cache + retard = largeur d'un via (738 mm)
        _, x_ret, l_ret = d["retard"]
        self.assertEqual(x_ret + l_ret, d["via1"][2])
        self.assertEqual(d["via1"][1], d["heure"][1])
        self.assertLess(d["minute"][1] + d["minute"][2], G.CACHE_LIGNE1[0] + 1)
        self.assertLessEqual(G.CACHE_LIGNE1[1], x_ret)
        self.assertEqual([d[k][0] for k in ("heure", "via1", "via2")], [0, 1, 2])

    def test_styles_categories(self):
        ec = G.style_palette("categorie", 3)
        self.assertEqual((ec["fond"], ec["texte"], ec["italique"]), (G.ROUGE_CFF, G.BLANC, True))
        regio = G.style_palette("categorie", 16)          # Regio + œil : bleu / blanc
        self.assertEqual((regio["fond"], regio["oeil"]), (G.BLEU_CFF, True))
        autobus = G.style_palette("categorie", 1)         # 5) bleu / jaune
        self.assertEqual((autobus["fond"], autobus["texte"]), (G.BLEU_CFF, G.JAUNE))
        self.assertEqual(G.style_palette("categorie", 29)["zone_gauche"], "R")
        self.assertEqual(G.style_palette("categorie", 31)["cartouche"], "Lyria")
        self.assertFalse(G.style_palette("via1", 3)["italique"])
        self.assertEqual(G.texte_palette("categorie", 14), "RX")       # œil dessiné à part
        self.assertEqual(G.texte_palette("categorie", 29), "Regio")
        self.assertEqual(G.texte_palette("destination", 61), "")       # neutre
        for pos in G.OEIL_CATEGORIE:
            self.assertIn(G.F.OEIL, G.F.TEXTES_CATEGORIE[pos])

    def test_ligne_protocole(self):
        # même format que le Palinc.log livré avec Palinc_Test
        valeurs = {"serie": "130703", "type": "2", "adresse": "255", "pulses": "0",
                   "i_repos": "<12", "i_rot": "< 170"}
        ligne = G.ligne_protocole(valeurs, "OK", time.strptime("13-12-11 10:55:48",
                                                                "%d-%m-%y %H:%M:%S"))
        self.assertEqual(ligne, "13-12-11,10:55:48 ,   130703,  2, 255,  0,   <12, < 170,OK"
                                + " " * 24)
        self.assertEqual(len(ligne), len(G.ENTETE_PROTOCOLE))


class TestFiltre(unittest.TestCase):
    """Entrées et filtre des listes de palettes (sans affichage)."""

    def entrees(self, cle):
        return G.entrees_champ(G.F.CHAMPS_PAR_CLE[cle])

    def test_entrees(self):
        dest = self.entrees("destination")
        self.assertEqual([e.legende for e in dest[:2]], ["neutre", "@"])
        self.assertEqual(dest[0].position, 61)                      # neutre = dernière
        self.assertEqual(dest[1].position, G.F.POSITION_ABSENTE)
        self.assertEqual(len(dest), 2 + len(G.F.CHAMPS_PAR_CLE["destination"].textes))
        minutes = [G.F.CHAMPS_PAR_CLE["minute"].textes[e.position]
                   for e in self.entrees("minute")[2:]]
        self.assertEqual(minutes, [f"{m:02d}" for m in range(60)])   # 00 à 59

    def test_filtre_sans_accents_ni_majuscules(self):
        f = G.filtrer_entrees
        self.assertEqual([e.position for e in f(self.entrees("destination"), "Laus")], [26])
        self.assertEqual([e.position for e in f(self.entrees("destination"), "LAUSANNE")], [26])
        zurich = f(self.entrees("destination"), "zurich")
        self.assertTrue(zurich)
        textes = G.F.CHAMPS_PAR_CLE["destination"].textes
        self.assertTrue(all("Zürich" in textes[e.position] for e in zurich))
        self.assertEqual(len(f(self.entrees("via1"), "")), len(self.entrees("via1")))
        self.assertEqual(f(self.entrees("via1"), "xyzzy"), [])

    def test_ordre_du_filtre(self):
        f = G.filtrer_entrees
        self.assertEqual(f(self.entrees("heure"), "1")[0].position, 1)        # 1 avant 10
        self.assertEqual(G.F.CHAMPS_PAR_CLE["minute"].textes[
            f(self.entrees("minute"), "5")[0].position], "05")
        self.assertEqual(f(self.entrees("categorie"), "#14")[0].position, 14)
        self.assertEqual(f(self.entrees("destination"), "@")[0].position,
                         G.F.POSITION_ABSENTE)
        self.assertEqual(f(self.entrees("destination"), "neutre")[0].position, 61)


class TestReglages(unittest.TestCase):
    """Fichier de réglages (sans affichage)."""

    def setUp(self):
        self.dossier = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.dossier, True)
        self.fichier = os.path.join(self.dossier, "FlapFlap", "reglages.json")

    def ecrire_brut(self, texte):
        os.makedirs(os.path.dirname(self.fichier), exist_ok=True)
        with open(self.fichier, "w", encoding="utf-8") as f:
            f.write(texte)

    def test_emplacement(self):
        win = G.chemin_reglages("win32", {"APPDATA": r"C:\Users\x\AppData\Roaming"})
        self.assertEqual(win, os.path.join(r"C:\Users\x\AppData\Roaming", "FlapFlap",
                                           "reglages.json"))
        linux = G.chemin_reglages("linux", {})
        self.assertEqual(linux, os.path.join(os.path.expanduser("~"), ".config", "flapflap",
                                             "reglages.json"))
        depot = os.path.dirname(os.path.abspath(G.__file__))
        self.assertFalse(G.chemin_reglages().startswith(depot))      # hors du dépôt

    def test_aller_retour(self):
        r = G.reglages_defaut()
        r.update(port="COM5", liaison="relecture", adresse=21, delai_verif=20,
                 maintenir=False, theme="dark", journal_ouvert=True)
        r["composition"].update(heure=14, destination=26, via1=G.F.POSITION_ABSENTE)
        G.ecrire_reglages(self.fichier, r)
        relu, erreurs = G.charger_reglages(self.fichier)
        self.assertEqual((relu, erreurs), (r, []))
        # composition en numéros de position, pas en texte
        with open(self.fichier, encoding="utf-8") as f:
            brut = json.load(f)
        self.assertEqual(brut["composition"]["destination"], 26)
        self.assertIsNone(brut["composition"]["minute"])

    def test_fichier_absent(self):
        self.assertEqual(G.charger_reglages(self.fichier), (G.reglages_defaut(), []))

    def test_fichier_corrompu(self):
        for contenu in ("{pas du json", "", "[1, 2, 3]", "\x00\x01",
                        "[" * 100000):
            self.ecrire_brut(contenu)
            r, erreurs = G.charger_reglages(self.fichier)
            self.assertEqual(r, G.reglages_defaut(), repr(contenu[:20]))
            self.assertEqual(len(erreurs), 1, repr(contenu[:20]))
        with open(self.fichier, "wb") as f:
            f.write(b"\xff\xfe\x00 pas de l'UTF-8")
        r, erreurs = G.charger_reglages(self.fichier)
        self.assertEqual((r, len(erreurs)), (G.reglages_defaut(), 1))

    def test_valeurs_invalides_ignorees(self):
        self.ecrire_brut(json.dumps({
            "port": "COM7", "liaison": "RS485 : envoi seul", "adresse": 300,
            "delai_verif": 5, "maintenir": "oui", "theme": "violet", "journal_ouvert": True,
            "composition": {"heure": 14, "minute": "32", "destination": 99,
                            "via1": -1, "via2": True, "inconnu": 3}}))
        r, erreurs = G.charger_reglages(self.fichier)
        defaut = G.reglages_defaut()
        self.assertEqual(r["port"], "COM7")                         # valeurs valides gardées
        self.assertTrue(r["journal_ouvert"])
        self.assertEqual(r["composition"]["heure"], 14)
        self.assertEqual(r["composition"]["via1"], G.F.POSITION_ABSENTE)
        for cle in ("liaison", "adresse", "delai_verif", "maintenir", "theme"):
            self.assertEqual(r[cle], defaut[cle], cle)
        for cle in ("minute", "destination", "via2"):
            self.assertIsNone(r["composition"][cle], cle)
        self.assertEqual(len(erreurs), 8, erreurs)
        r, erreurs = G.valider_reglages({"composition": [1, 2]})
        self.assertEqual((r, len(erreurs)), (defaut, 1))

    def test_ecriture_atomique(self):
        G.ecrire_reglages(self.fichier, G.reglages_defaut())
        dossier = os.path.dirname(self.fichier)
        self.assertEqual(os.listdir(dossier), ["reglages.json"])    # pas de .tmp restant
        # échec au renommage : l'ancien fichier reste entier, le temporaire disparaît
        nouveau = dict(G.reglages_defaut(), adresse=99)
        original = G.os.replace

        def replace_en_panne(src, dst):
            raise OSError("disque plein (simulé)")
        G.os.replace = replace_en_panne
        try:
            with self.assertRaises(OSError):
                G.ecrire_reglages(self.fichier, nouveau)
        finally:
            G.os.replace = original
        self.assertEqual(os.listdir(dossier), ["reglages.json"])
        self.assertEqual(G.charger_reglages(self.fichier)[0]["adresse"], G.F.ADRESSE_DEFAUT)


class FauxLien:
    """Remplace F.Liaison : enregistre les envois, ne répond à aucune question."""

    def __init__(self):
        self.ser = SimpleNamespace(port="COM99")
        self.envois, self.questions = [], []
        self.verbeux, self.timeout = False, 1.0
        self.ferme = False

    def envoyer(self, trame):
        self.envois.append(trame)

    def questionner(self, adresse, questions):
        self.questions.append(questions)
        return [], [], b""

    def envoyer_break(self, attente=0.3):
        pass

    def fermer(self):
        self.ferme = True


@unittest.skipUnless(AFFICHAGE, "pas d'affichage")
class TestInterface(unittest.TestCase):
    """Structure de la fenêtre, sans port série (tourne aussi sous Windows)."""

    def setUp(self):
        self.dossier = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.dossier, True)
        self.addCleanup(G.ctk.set_appearance_mode, "system")
        self.fichier = os.path.join(self.dossier, "FlapFlap", "reglages.json")
        self.app = self.lancer()

    def lancer(self):
        """Une fenêtre avec ses réglages dans un dossier temporaire (jamais dans
        le vrai %APPDATA%), fermée à la fin du test."""
        app = G.Application(fichier_reglages=self.fichier)
        app.var_maintenir.set(False)
        self.attentes = []
        app._attendre = lambda s: self.attentes.append(s)
        def fermer():
            try:
                app.quitter()
            except tk.TclError:
                pass                     # déjà fermée par le test
        self.addCleanup(fermer)
        attendre(app, lambda: False, 0.2)
        return app

    def connecter_faux(self):
        a = self.app
        a.lien, a.cible_connectee = FauxLien(), a.cible()
        a._maj_etat_boutons()
        return a.lien

    def finir(self):
        self.assertTrue(attendre(self.app, lambda: not self.app.occupe))
        self.app.update()

    def test_vue_affichage_au_demarrage(self):
        a = self.app
        self.assertEqual(a.vue, G.VUE_AFFICHAGE)
        self.assertTrue(a.vues[G.VUE_AFFICHAGE].winfo_ismapped())
        self.assertFalse(a.vues[G.VUE_MODULES].winfo_ismapped())
        self.assertFalse(hasattr(a, "onglets"))          # plus de CTkTabview
        self.assertIn("Affichage", a.bt_vue.cget("text"))

    def test_bascule_des_reglages_serie(self):
        a = self.app
        self.assertEqual((a.var_baud.get(), a.var_format.get()), ("9600", "7E1"))
        a.montrer_vue(G.VUE_MODULES)
        a.montrer_vue(G.VUE_AFFICHAGE)
        a.montrer_vue(G.VUE_MODULES)                     # changements rapprochés
        attendre(a, lambda: False, 0.3)
        self.assertTrue(a.vues[G.VUE_MODULES].winfo_ismapped())
        self.assertFalse(a.vues[G.VUE_AFFICHAGE].winfo_ismapped())
        self.assertEqual((a.var_baud.get(), a.var_format.get()), ("19200", "8N2"))
        # connecté au bus : changer de vue ne touche pas aux réglages en service
        self.connecter_faux()
        a.montrer_vue(G.VUE_AFFICHAGE)
        self.assertEqual((a.var_baud.get(), a.var_format.get()), ("19200", "8N2"))
        # à la déconnexion, la liaison reprend les réglages de la vue affichée
        a.basculer_connexion()
        self.assertIsNone(a.lien)
        self.assertEqual((a.var_baud.get(), a.var_format.get()), ("9600", "7E1"))

    def test_menu_des_vues(self):
        a = self.app
        a.basculer_menu_vues()
        a.update()
        self.assertTrue(a.menu_vues.winfo_ismapped())
        a.entrees_vues[G.VUE_MODULES].invoke()
        a.update()
        self.assertFalse(a.menu_vues.winfo_ismapped())
        self.assertEqual(a.vue, G.VUE_MODULES)

    def test_panneau_parametres_sans_changer_la_fenetre(self):
        a = self.app
        a.update()
        taille = (a.winfo_width(), a.winfo_height())
        a.basculer_parametres()
        a.update()
        self.assertTrue(a.panneau.winfo_ismapped())
        self.assertEqual((a.winfo_width(), a.winfo_height()), taille)
        # tout le panneau tient dans la fenêtre (section Thème comprise)
        bas = a.seg_theme.winfo_rooty() + a.seg_theme.winfo_height()
        self.assertLessEqual(bas, a.panneau.winfo_rooty() + a.panneau.winfo_height())
        a.basculer_parametres()                          # ☰ referme
        a.update()
        self.assertFalse(a.panneau.winfo_ismapped())
        self.assertEqual((a.winfo_width(), a.winfo_height()), taille)
        a.basculer_parametres()
        a._clic_global(SimpleNamespace(widget=a.apercu))  # clic à côté : referme
        a.update()
        self.assertFalse(a.panneau.winfo_ismapped())
        a.basculer_parametres()
        a._clic_global(SimpleNamespace(widget=a.ck_maintenir))   # clic dedans : reste
        self.assertIs(a.calque, a.panneau)
        a._fermer_calque()                               # Échap

    def test_boutons_renommes(self):
        a = self.app
        self.assertEqual(a.bt_afficher.cget("text"), "Envoyer au FLAPFLAP")
        self.assertEqual(a.bt_effacer.cget("text"), "Effacer l'affichage")
        self.assertEqual(a.bt_etat.cget("text"), "Lire l'état du FLAPFLAP")
        self.assertEqual(a.var_liaison.get(), "RS232 : envoi seul")
        self.assertEqual([rb.cget("text") for rb in a.rb_liaison],
                         ["RS232 : envoi seul", "RS232 : avec relecture"])

    def test_aide_et_journal_repliable(self):
        a = self.app
        self.assertFalse(a.cadre_journal.winfo_ismapped())     # replié au démarrage
        a.basculer_journal()
        a.update()
        self.assertTrue(a.cadre_journal.winfo_ismapped())
        a.basculer_aide()
        a.update()
        self.assertTrue(a.aide.winfo_ismapped())
        self.assertIn("RS232", a.lb_aide.cget("text"))
        a.log("Envoyé : essai", "ok")
        self.assertEqual(a.lb_statut.cget("text"), "Envoyé : essai")

    def test_delai_de_verification_reglable(self):
        a = self.app
        for tape, attendu in (("5", "12"), ("99", "60"), ("abc", "13"), ("20", "20")):
            a.var_delai_verif.set(tape)
            a.ch_delai.normaliser()
            self.assertEqual(a.var_delai_verif.get(), attendu, tape)
        a.var_liaison.set(G.LIAISON_BIDIR)
        a._changer_liaison()
        lien = self.connecter_faux()
        a.var_delai_verif.set("17")
        choisir(a, "heure", "7")
        a.afficher()
        self.finir()
        self.assertEqual(self.attentes, [17])
        self.assertEqual(len(lien.envois), 1)
        self.assertIn("Vérification dans 17 s", journal(a))
        # envoi seul : pas de vérification, champ du délai grisé
        a.var_liaison.set(G.LIAISON_ENVOI)
        a._changer_liaison()
        self.assertEqual(a.ch_delai.entree.cget("state"), "disabled")
        a.afficher()
        self.finir()
        self.assertEqual(self.attentes, [17])

    # -- sélecteur de palettes
    def test_selecteur_recherche_et_clavier(self):
        a = self.app
        liste = a.liste_palettes
        dest = a.selecteurs["destination"]
        dest.ouvrir()
        a.update()
        self.assertIs(a.calque, liste)
        self.assertTrue(liste.winfo_ismapped())
        self.assertEqual(liste.visibles[liste.surligne].position, 61)   # valeur actuelle
        liste.taper("Laus")
        self.assertEqual(liste.visibles[0].position, 26)
        liste.touche("Return")
        self.assertIsNone(a.calque)
        self.assertEqual(dest.position, 26)
        self.assertEqual(a.apercu.textes["destination"], "Lausanne")
        self.assertTrue(a.var_trame.get().endswith(";<EOT>"))          # code de Lausanne
        # flèches : neutre -> @ -> 1re palette ; Pg↓ / Pg↑ restent dans la liste
        cat = a.selecteurs["categorie"]
        cat.ouvrir()
        liste.touche("Down")
        liste.touche("Down")
        liste.touche("Return")
        self.assertEqual(cat.position, cat.entrees[2].position)
        cat.ouvrir()
        for _ in range(20):
            liste.touche("Next")
        self.assertEqual(liste.surligne, len(liste.visibles) - 1)
        for _ in range(20):
            liste.touche("Prior")
        self.assertEqual(liste.surligne, 0)
        # Échap : rien ne change, la liste se ferme
        liste.touche("Down")
        liste.touche("Escape")
        self.assertIsNone(a.calque)
        self.assertEqual(cat.position, cat.entrees[2].position)
        # une lettre tapée sur le bouton ouvre la liste filtrée
        via = a.selecteurs["via1"]
        via._touche(SimpleNamespace(keysym="s", char="s"))
        self.assertIs(a.calque, liste)
        self.assertEqual(liste.recherche.get(), "s")
        self.assertTrue(all("s" in e.recherche for e in liste.visibles))
        via.ouvrir()                                     # 2e clic sur le bouton : ferme
        self.assertIsNone(a.calque)

    def test_molette_et_pave_tactile(self):
        a = self.app
        liste = a.liste_palettes
        a.selecteurs["destination"].ouvrir()
        a.update()
        haut = lambda: round(liste.canvas.canvasy(0) / liste.hl)  # noqa: E731  1re ligne visible
        liste.canvas.event_generate("<MouseWheel>", delta=-120, x=20, y=20)  # un cran
        self.assertEqual(haut(), 3)
        # sur le champ de recherche aussi (le pointeur n'est pas sur les palettes)
        liste.recherche._entry.event_generate("<MouseWheel>", delta=-120, x=5, y=5)
        self.assertEqual(haut(), 6)
        liste.canvas.event_generate("<MouseWheel>", delta=120, x=20, y=20)
        self.assertEqual(haut(), 3)
        # petits pas (pavé tactile, souris fine) : additionnés, 40 = une ligne
        for _ in range(4):
            a._molette(SimpleNamespace(widget=liste.canvas, delta=-10))
        self.assertEqual(haut(), 4)
        # Tk 9 : <TouchpadScroll>, deltas X/Y regroupés dans un entier
        if a.tk.call("info", "commands", "::tk::PreciseScrollDeltas"):
            a._molette_fine(SimpleNamespace(widget=liste.canvas, delta=(-80) & 0xFFFF))
            self.assertEqual(haut(), 6)
        position = haut()
        # hors de la liste : rien ne défile
        a._molette(SimpleNamespace(widget=a.apercu, delta=-120))
        self.assertEqual(haut(), position)

    def test_neutre_et_hors_service(self):
        a = self.app
        choisir(a, "heure", "7")
        dest = a.selecteurs["destination"]
        dest.ouvrir()
        a.liste_palettes.touche("Down")                  # « module absent (@) »
        a.liste_palettes.touche("Return")
        self.assertEqual(dest.position, G.F.POSITION_ABSENTE)
        self.assertEqual(a.composer(), b"\x01\x12020\x02\x0cH      @\x04")
        self.assertEqual(a.apercu.positions["destination"], G.F.POSITION_ABSENTE)
        self.assertEqual(dest.lb_legende.cget("text"), "@")
        dest.ouvrir()
        a.liste_palettes.taper("neutre")
        a.liste_palettes.touche("Return")
        self.assertEqual(a.composer(), b"\x01\x12020\x02\x0cH       \x04")

    def test_maintenant(self):
        a = self.app
        avant = time.localtime()
        a._heure_actuelle()
        textes = a.apercu.textes
        self.assertEqual(textes["heure"], f"{avant.tm_hour}.")
        self.assertIn(textes["minute"], (f"{avant.tm_min:02d}", f"{(avant.tm_min + 1) % 60:02d}"))

    def test_rendu_partage_avec_l_apercu(self):
        a = self.app
        appels = []
        original = G.dessiner_palette

        def espion(canvas, *args, **kw):
            appels.append(canvas)
            return original(canvas, *args, **kw)
        G.dessiner_palette = espion
        self.addCleanup(setattr, G, "dessiner_palette", original)
        a.apercu.dessiner()
        a.selecteurs["categorie"].dessiner()
        a.selecteurs["categorie"].ouvrir()
        self.assertIn(a.apercu, appels)
        self.assertIn(a.selecteurs["categorie"].canvas, appels)
        self.assertIn(a.liste_palettes.canvas, appels)
        # un texte trop long pour une petite palette passe sur deux lignes
        texte, _ = a.polices.ajuster("env. 2 minutes plus tard", 71, 34, 15, "bold")
        self.assertIn("\n", texte)

    def test_liste_destination_rapide(self):
        a = self.app
        dest = a.selecteurs["destination"]
        durees = []
        for _ in range(3):
            t0 = time.perf_counter()
            dest.ouvrir()
            a.update_idletasks()
            durees.append(time.perf_counter() - t0)
            # seules les lignes visibles sont dessinées
            self.assertLessEqual(len(a.liste_palettes.dessinees), G.LIGNES_LISTE_MAX + 1)
            self.assertGreater(len(a.liste_palettes.visibles), G.LIGNES_LISTE_MAX + 1)
            a._fermer_calque()
        self.assertLess(min(durees), 0.1, durees)        # mesuré : ~20 ms sous Windows

    def test_erreur_adresse(self):
        a = self.app
        a.var_adresse.set("300")
        self.assertIsNone(a.composer())
        self.assertTrue(a.lb_erreur.cget("text"))
        self.assertTrue(a.lb_erreur.grid_info())
        a.var_adresse.set("20")
        self.assertIsNotNone(a.composer())
        self.assertFalse(a.lb_erreur.grid_info())

    # -- réglages enregistrés
    def test_sauvegarde_et_rechargement(self):
        a = self.app
        for cle, valeur in (("heure", "14"), ("minute", "32"), ("categorie", "#5"),
                            ("via1", "@"), ("destination", "Lausanne")):
            choisir(a, cle, valeur)
        trame = a.composer()
        a.var_port.set("COM42")
        a.var_liaison.set(G.LIAISON_BIDIR)
        a.var_adresse.set("21")
        a.var_delai_verif.set("25")
        a.var_maintenir.set(False)
        a.var_theme.set("Sombre")
        a._changer_theme("Sombre")
        a.basculer_journal(True)
        a.montrer_vue(G.VUE_MODULES)
        a.quitter()                                      # écrit à la fermeture
        with open(self.fichier, encoding="utf-8") as f:
            brut = json.load(f)
        self.assertEqual(brut["composition"]["destination"], 26)
        self.assertEqual(brut["composition"]["via1"], -1)
        self.assertEqual((brut["port"], brut["liaison"], brut["theme"]),
                         ("COM42", "relecture", "dark"))
        b = self.lancer()
        self.assertEqual(b.vue, G.VUE_AFFICHAGE)         # toujours Affichage au démarrage
        self.assertEqual(b.selecteurs["destination"].position, 26)
        self.assertEqual(b.selecteurs["via1"].position, G.F.POSITION_ABSENTE)
        self.assertEqual(b.apercu.textes["heure"], "14.")
        self.assertEqual(b.var_liaison.get(), G.LIAISON_BIDIR)
        self.assertEqual(b.var_adresse.get(), "21")
        self.assertEqual(b.var_delai_verif.get(), "25")
        self.assertFalse(b.var_maintenir.get())
        self.assertEqual((b.var_theme.get(), G.ctk.get_appearance_mode()), ("Sombre", "Dark"))
        self.assertTrue(b.journal_ouvert)
        self.assertEqual(b.composer(), trame.replace(b"\x12020", b"\x12021"))  # adresse 21
        self.assertEqual(b._port_choisi(), "COM42")      # aucun port réel : gardé tel quel

    def test_sauvegarde_differee_d_une_seconde(self):
        a = self.app
        self.assertFalse(os.path.exists(self.fichier))  # rien d'écrit au démarrage
        choisir(a, "destination", "Sion")
        a.var_adresse.set("2")
        a.var_adresse.set("22")                          # frappe : une seule écriture
        attendre(a, lambda: False, 0.5)
        self.assertFalse(os.path.exists(self.fichier))
        self.assertTrue(attendre(a, lambda: os.path.exists(self.fichier), 2.0))
        r, erreurs = G.charger_reglages(self.fichier)
        self.assertEqual((r["adresse"], erreurs), (22, []))
        self.assertEqual(r["composition"]["destination"],
                         G.F.resoudre_valeur(G.F.CHAMPS_PAR_CLE["destination"], "Sion"))

    def test_fichier_corrompu_au_demarrage(self):
        self.app.quitter()
        with open(self.fichier, "w", encoding="utf-8") as f:
            f.write('{"adresse": 20, "composition": {"destination"')
        b = self.lancer()
        self.assertIn("corrompu", journal(b))
        self.assertEqual(b.var_adresse.get(), "20")
        self.assertEqual(b.selecteurs["destination"].position, 61)  # neutre
        b.quitter()                                      # réécrit un fichier valide
        self.assertEqual(G.charger_reglages(self.fichier)[1], [])

    def test_plaque_de_voie(self):
        """Cotes mesurées à Sierre, comme rendu.ts (rendu.test.ts)."""
        a = self.app.apercu
        textes = {}
        for i in a.find_all():
            if a.type(i) == "text" and a.itemcget(i, "text") in ("Voie", a.voie):
                textes[a.itemcget(i, "text")] = i
        self.assertEqual(set(textes), {"Voie", "3"})
        cadre, = [i for i in a.find_all() if a.type(i) == "polygon" and a.itemcget(i, "outline") == G.BLANC]
        xs, ys = a.coords(cadre)[::2], a.coords(cadre)[1::2]
        p = G.PLAQUE_MM
        s = (max(xs) - min(xs)) / (p["cote"] - p["trait"])      # px par mm
        self.assertAlmostEqual((max(ys) - min(ys)) / s, p["cote"] - p["trait"], places=3)
        gauche, haut = min(xs) - p["trait"] / 2 * s, min(ys) - p["trait"] / 2 * s
        for texte, x, base in (("Voie", 33, 48.5), ("3", 113, 195.5)):
            tx, ty = a.coords(textes[texte])
            police = tkfont.Font(root=a, font=a.itemcget(textes[texte], "font"))
            self.assertAlmostEqual((tx - gauche) / s, x, places=3)
            self.assertAlmostEqual((ty + police.metrics("ascent") - haut) / s, base, places=3)
            self.assertEqual(a.itemcget(textes[texte], "fill"), G.BLANC)
        self.assertEqual(a.itemcget(textes["3"], "anchor"), "n")


@unittest.skipUnless(hasattr(os, "openpty") and tty is not None, "pty indisponible (Windows)")
class Base(unittest.TestCase):
    def setUp(self):
        self.maitre, self.esclave = os.openpty()
        tty.setraw(self.maitre)
        tty.setraw(self.esclave)
        self.port = os.ttyname(self.esclave)
        self.addCleanup(setattr, G.F, "DELAI_APRES_BREAK_S", G.F.DELAI_APRES_BREAK_S)
        G.F.DELAI_APRES_BREAK_S = 0.02 # BREAK avant affichage sans attendre 2 s
        self.dossier = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.dossier, True)
        self.app = G.Application(fichier_reglages=os.path.join(self.dossier, "reglages.json"))
        self.attentes = []             # délais de vérification demandés (accélérés)
        self.app._attendre = lambda s: (self.attentes.append(s), time.sleep(0.3))
        self.app.var_port.set(self.port)
        self.app.var_maintenir.set(False)
        self.confirmations = []
        self.reponse_confirmation = True
        self.app.confirmer = lambda t, m: (self.confirmations.append(m),
                                           self.reponse_confirmation)[1]
        self.sim = None

    def tearDown(self):
        if self.sim:
            self.sim.stop = True
        self.app.quitter()
        os.close(self.maitre)
        os.close(self.esclave)

    def finir(self):
        self.assertTrue(attendre(self.app, lambda: not self.app.occupe))
        time.sleep(0.1)
        self.app.update()


class TestTableau(Base):
    def connecter(self, liaison=G.LIAISON_BIDIR, **kw):
        self.sim = CotapiSimule(self.maitre, **kw)
        self.sim.start()
        self.app.var_liaison.set(liaison)
        self.app._changer_liaison()
        self.app.basculer_connexion()
        self.assertIsNotNone(self.app.lien, journal(self.app))
        self.finir()

    def test_valeurs_par_defaut(self):
        a = self.app
        self.assertEqual(a.var_adresse.get(), "20")
        self.assertTrue(a.envoi_seul())                  # RS232 : envoi seul
        self.assertEqual(a.var_liaison.get(), "RS232 : envoi seul")
        self.assertFalse(a.var_rts.get())                # RTS levé en permanence
        self.assertFalse(hasattr(a, "var_break_avant"))  # case BREAK retirée (ERP suffit)
        self.assertIn(14, [e.position for e in a.selecteurs["categorie"].entrees])
        self.assertEqual((a.vue, a.cible()), (G.VUE_AFFICHAGE, G.CIBLE_TABLEAU))
        self.assertEqual((a.var_baud.get(), a.var_format.get()), ("9600", "7E1"))
        self.assertFalse(hasattr(a, "mode_face2"))        # face 2 retirée
        choisir(a, "heure", "7")
        self.assertEqual(a.composer(), b"\x01\x12020\x02\x0cH       \x04")   # STX ERP

    def test_envoi_seul_aucune_question(self):
        self.connecter(liaison=G.LIAISON_ENVOI, adresse=20)
        a = self.app
        self.assertEqual(a.ck_verifier.cget("state"), "disabled")
        self.assertEqual(a.bt_chercher.cget("state"), "disabled")
        breaks = []
        original = a.lien.envoyer_break
        a.lien.envoyer_break = lambda attente=0.3: (breaks.append(attente),
                                                     original(attente=attente))
        choisir(a, "heure", "7")
        choisir(a, "minute", "05")
        choisir(a, "categorie", "#14")
        a.afficher()
        self.finir()
        self.assertEqual(self.sim.questions, 0)
        self.assertEqual(self.sim.affiche[0], "HF /    ")
        self.assertEqual(a.apercu.textes["categorie"], "RX \U0001F441")
        # affichages successifs sans redémarrage du tableau (ERP en tête)
        choisir(a, "minute", "32")
        a.afficher()
        self.finir()
        self.assertEqual(self.sim.affiche[0], 'H" /    ')
        choisir(a, "categorie", None)
        a.afficher()
        self.finir()
        self.assertEqual(self.sim.affiche[0], 'H"      ')
        self.assertEqual(breaks, [])                     # jamais de BREAK
        self.sim.affiche = ["HF      "]                  # suite du test : maintien
        # maintien : l'affichage est renvoyé tel quel, toujours sans question
        a.var_maintenir.set(True)
        a._maintien()
        self.finir()
        self.assertEqual(len(self.sim.recus), 4)
        self.assertEqual(self.sim.recus[2], self.sim.recus[3])
        self.assertEqual(self.sim.questions, 0)
        self.assertIn("affichage renvoyé", journal(a))

    def test_lire_etat_en_envoi_seul(self):
        self.connecter(liaison=G.LIAISON_ENVOI, adresse=20)
        self.app.lire_etat()                             # question explicite autorisée
        self.finir()
        # M2 seul, puis une question par message (S0 S1 S2 S3 S4 R4 R3 R2 R1)
        self.assertEqual(self.sim.questions, 10)
        self.assertEqual(self.confirmations, [])
        self.assertIn("R2 (palettes réellement affichées)", journal(self.app))

    def test_connexion_relecture_et_echo(self):
        self.connecter(adresse=20, echo=True)
        txt = journal(self.app)
        self.assertIn("« 46466666 »", txt)
        self.assertIn("PF", txt)
        self.assertEqual(self.app.bt_afficher.cget("state"), "normal")

    def test_alerte_mode_test(self):
        self.connecter(adresse=20, test_local=True)
        a = self.app
        self.assertTrue(a.lb_alerte.winfo_ismapped() or a.lb_alerte.grid_info())
        self.assertIn("mode TEST", a.lb_alerte.cget("text"))      # barre d'état
        a.var_verifier.set(False)
        choisir(a, "heure", "8")
        a.afficher()
        self.finir()
        self.assertIn("mode TEST", journal(a))

    def test_afficher_et_relire(self):
        self.connecter(adresse=20, echo=True)
        a = self.app
        for cle, valeur in (("heure", "14"), ("minute", "32"), ("categorie", "#17"),
                            ("via1", "sion"), ("via2", "#22"), ("destination", "Laus")):
            choisir(a, cle, valeur)
        # R4 sur 2 lignes : seule la face 1 est envoyée quand même
        self.assertEqual(a.composer(), b'\x01\x12020\x02\x0cO" 20 7;\x04')
        a.afficher()
        self.finir()
        self.assertEqual(self.sim.affiche, ['O" 20 7;', '        '])
        self.assertIn("Toutes les palettes sont en place.", journal(a))
        self.assertEqual(a.relu.textes["destination"], "Lausanne")
        self.assertEqual(a.relu.textes["heure"], "14.")

    def test_controleur_une_face(self):
        self.connecter(adresse=20, faces=1)
        a = self.app
        choisir(a, "heure", "7")
        a.afficher()
        self.finir()
        self.assertEqual(self.sim.affiche, ["H       "])

    def test_pas_de_reponse(self):
        self.connecter(adresse=20)
        self.app.var_adresse.set("21")
        self.app.lire_etat()
        self.finir()
        self.assertIn("Pas de réponse de l'adresse 021", journal(self.app))

    def test_effacer(self):
        self.connecter(adresse=20, faces=1)
        self.sim.affiche = ["OB 20 7;"]
        self.app.effacer()
        self.finir()
        self.assertEqual(self.sim.affiche, ["        "])

    def test_reinitialiser(self):
        self.connecter(liaison=G.LIAISON_ENVOI, adresse=20)
        self.app.reinitialiser()
        self.finir()
        self.assertIn("BREAK envoyé", journal(self.app))

    def test_recherche_puis_arret(self):
        self.app.var_adresse.set("0")
        self.connecter(adresse=3)
        a = self.app
        a.chercher_tableau()
        self.assertEqual(a.bt_chercher.cget("text"), "Arrêter")
        self.assertTrue(attendre(a, lambda: "adresse 003" in journal(a), 10))
        a.chercher_tableau()
        self.finir()
        self.assertIn("Recherche arrêtée", journal(a))
        self.assertEqual(a.var_adresse.get(), "3")
        self.assertEqual(a.bt_chercher.cget("text"), "Chercher l'adresse du tableau")

    def test_maintien_relecture_renvoie_apres_redemarrage(self):
        self.connecter(adresse=20, faces=1)
        a = self.app
        a.derniere_trame = b"\x01\x12020\x02H       \x04"
        self.sim.s0 = "B"
        a.var_maintenir.set(True)
        a._maintien()
        self.finir()
        self.assertIn("texte renvoyé", journal(a))
        self.assertEqual(self.sim.affiche, ["H       "])


class TestModules(Base):
    def connecter(self, echo=True):
        self.sim = BusSimule(self.maitre, {
            0: dict(pos=14, type=1, serie=b"\x01\x88\x3f\x00"),
            1: dict(pos=1, type=2, serie=b"\x02\x00\x00\x00"),
            255: dict(pos=0, type=2, serie=b"\x09\x00\x00\x00"),
        }, echo=echo)
        self.sim.start()
        a = self.app
        a.montrer_vue(G.VUE_MODULES)
        self.assertEqual((a.var_baud.get(), a.var_format.get()), ("19200", "8N2"))
        a.basculer_connexion()
        self.assertIsNotNone(a.lien, journal(a))
        a.lien.timeout = 0.03                # recherche rapide sur le bus simulé
        self.finir()

    def test_boutons_selon_cible(self):
        self.connecter()
        a = self.app
        self.assertEqual(a.bt_afficher.cget("state"), "disabled")
        self.assertEqual(a.bt_lire_mod.cget("state"), "normal")
        self.assertEqual(a.bt_suivant.cget("state"), "normal")
        self.assertEqual(a.bt_chercher_mod.cget("text"), "Rechercher adresse")

    def test_voie_fixe(self):
        self.assertEqual(self.app.apercu.voie, "3")
        self.assertEqual(self.app.relu.voie, "3")
        self.assertFalse(hasattr(self.app, "var_voie"))

    def test_chercher_lire_aller(self):
        self.connecter()
        a = self.app
        a.chercher_modules()
        self.assertTrue(attendre(a, lambda: not a.occupe, 30))
        self.app.update()
        self.assertEqual(sorted(a.arbre.get_children()), ["m0", "m1", "m255"])
        self.assertEqual(a.arbre.item("m1", "values")[1], "2 (62 palettes)")
        a.var_adr_mod.set("1")
        a.var_pos_mod.set("30")
        a.aller_module()
        self.finir()
        a.lire_module()
        self.finir()
        self.assertEqual(self.sim.modules[1]["pos"], 30)
        self.assertIn("position 30", a.lb_info_mod.cget("text"))
        self.assertEqual((a.var_nb_pos.get(), a.var_nouv_adr.get()), ("62", "1"))
        a.var_champ_mod.set("Minute")
        a._maj_texte_position()
        self.assertIn("00", a.lb_texte_pos.cget("text"))     # pos 30 = minute 00
        a.action_module("pas")
        self.finir()
        self.assertEqual(self.sim.modules[1]["pos"], 31)

    def demarrer(self):
        a = self.app
        a.demarrer()
        self.assertEqual(a.page_mod, 1)
        self.assertEqual(a.lb_titre_palinc.cget("text"), "Palinc Test 01")

    def test_sans_connexion(self):
        a = self.app
        a._aller_page(1)
        a.suivant()
        self.assertEqual(a.page_mod, 1)
        self.assertIn("Pas connecté", a.lb_msg_palinc.cget("text"))

    def test_changer_adresse(self):
        # fenêtre 01 : la case 6 différente de l'adresse actuelle renumérote
        self.connecter()
        self.demarrer()
        a = self.app
        a.var_adr_mod.set("255")
        self.assertEqual(a.var_nouv_adr.get(), "255")        # la case 6 suit
        a.var_nb_pos.set("62")
        a.var_nouv_adr.set("1")                               # déjà prise -> refus
        a.suivant()
        self.finir()
        self.assertIn("répond déjà", a.lb_msg_palinc.cget("text"))
        self.assertEqual(a.page_mod, 1)
        self.assertIn(255, self.sim.modules)
        a.var_nouv_adr.set("7")
        a.suivant()
        self.finir()
        self.assertIn("confirmée", journal(a))
        self.assertIn(7, self.sim.modules)
        self.assertNotIn(255, self.sim.modules)
        self.assertEqual(a.var_adr_mod.get(), "7")
        self.assertEqual(a.page_mod, 3)
        self.assertEqual(len(self.confirmations), 2)

    def test_nombre_positions_erreur(self):
        self.connecter()
        self.demarrer()
        a = self.app
        a.var_adr_mod.set("0")                                # type 1 = 40 positions
        a.var_nb_pos.set("62")
        a.suivant()
        self.finir()
        self.assertEqual(a.page_mod, 1)
        self.assertIn("Nombre de positions erreur", a.lb_msg_palinc.cget("text"))
        a.var_adr_mod.set("9")                                # personne
        a.suivant()
        self.finir()
        self.assertIn("La palette ne répond pas", a.lb_msg_palinc.cget("text"))

    def test_assistant_complet(self):
        self.connecter(echo=False)
        self.demarrer()
        a = self.app
        protocole = os.path.join(self.dossier, "Palinc.log")
        self.addCleanup(setattr, G, "FICHIER_PROTOCOLE", G.FICHIER_PROTOCOLE)
        G.FICHIER_PROTOCOLE = protocole
        # 01 : lecture [?], puis [Suivant] -> 03 et un tour (14 -> 13)
        a.var_adr_mod.set("0")
        a.lire_module()
        self.finir()
        self.assertEqual(a.var_nb_pos.get(), "40")
        self.assertEqual(a.var_serie.get(), str(0x003F8801))
        a.var_grand.set(False)
        self.assertEqual(a.var_i_rot.get(), "< 110")
        a.suivant()
        self.finir()
        self.assertEqual(a.page_mod, 3)
        self.assertEqual(self.sim.modules[0]["pos"], 13)
        # 03 : [Suivant] lance la calibration, [STEP], [Suivant] -> 04
        a.suivant()
        self.finir()
        self.assertTrue(a.calib_demarree)
        self.assertEqual(self.sim.calib, {0: True})
        a.action_module("pas")
        self.finir()
        a.suivant()
        self.assertEqual(a.page_mod, 4)
        # 04 : PULSE, position 5, [Suivant] : enregistrée puis position 0
        a.pulse(1)
        self.finir()
        self.assertEqual(a.var_pulses1.get(), 1)
        a.var_pos_calib.set("5")
        a.suivant()
        self.finir()
        self.assertIn("calibration enregistrée (position lue : 5)", journal(a))
        self.assertEqual(self.sim.modules[0]["pos"], 0)
        self.assertTrue(a.calib_validee)
        self.assertFalse(a.bt_suivant.winfo_ismapped())
        for _ in range(9):
            a.pulse(2)
            self.finir()
        self.assertEqual(a.var_pulses2.get(), 9)
        self.assertEqual(a.lb_limites.cget("text"), "Limites : 8 à 12")
        self.assertEqual(a.lb_pulses2.cget("text_color"), G.VERT)
        self.assertEqual(a.lb_etiquette.cget("text"), "0")
        # [Redémarrer] -> 05, [Protocoler] -> Palinc.log, retour en 01
        a.redemarrer()
        self.assertEqual(a.page_mod, 5)
        self.assertEqual(a.vars_protocole["pulses"].get(), "9")
        self.assertEqual(a.vars_protocole["type"].get(), "1")
        self.assertEqual(a.var_remarque.get(), "OK")
        a.protocoler(True)
        self.assertEqual(a.page_mod, 1)
        with open(protocole, "rb") as f:
            lignes = f.read().decode("latin-1").split("\r\n")
        self.assertEqual(lignes[0], G.ENTETE_PROTOCOLE)
        self.assertRegex(lignes[1], r"^\d\d-\d\d-\d\d,\d\d:\d\d:\d\d ,  4163585,  1,   0,  9,"
                                    r"   <12, < 110,OK +$")

    def test_pulses_hors_limites(self):
        a = self.app
        a.var_nb_pos.set("62")
        a.var_pulses2.set(12)
        self.assertEqual(a.lb_pulses2.cget("text_color"), G.ROUGE)
        a._vers_protocole()
        self.assertEqual(a.var_remarque.get(), "Pulses hors limites")


if __name__ == "__main__":
    unittest.main(verbosity=2)
