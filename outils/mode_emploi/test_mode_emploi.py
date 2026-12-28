"""Chaque contrôle du mode d'emploi, avec une faute volontaire.

    py -m unittest discover -s outils/mode_emploi -p "test_*.py"

Les sources sont copiées dans un dossier temporaire et abîmées là. Les tests de
mise en page ouvrent Edge ou Chrome sans fenêtre."""

import json
import re
import shutil
import tempfile
import unittest
from pathlib import Path

import controles
import faire_pdf

ICI = Path(__file__).resolve().parent
CHAPITRE = "materiel"  # le seul écrit dans les quatre langues au départ


class Copie(unittest.TestCase):
    def setUp(self):
        dossier = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.addCleanup(dossier.cleanup)
        self.ici = Path(dossier.name) / "mode_emploi"
        shutil.copytree(ICI, self.ici, ignore=shutil.ignore_patterns("images", "__pycache__", "*.py"))

    def remplacer(self, fichier: str, avant: str, apres: str, n: int = 1):
        f = self.ici / fichier
        texte = f.read_text(encoding="utf-8")
        self.assertIn(avant, texte, f"{fichier} a changé : revoir le test")
        f.write_text(texte.replace(avant, apres, n), encoding="utf-8", newline="\n")

    def lire(self, langues=("fr", "de", "it", "en"), chapitres=(CHAPITRE,)) -> faire_pdf.Manuel:
        manuel = faire_pdf.Manuel(langues, list(chapitres), True, self.ici)
        controles.sources(manuel)
        manuel.assembler()
        self.page = manuel.page(set())
        return manuel

    def faute(self, motif: str, **options):
        fautes = self.lire(**options).fautes
        self.assertTrue(any(re.search(motif, f) for f in fautes), f"« {motif} » non trouvé dans {fautes}")


class Sources(Copie):
    def test_sans_faute(self):
        self.assertEqual(self.lire().fautes, [])

    def test_etape_oubliee_dans_une_traduction(self):
        self.remplacer("chapitres/de/materiel.html", '<li>Prüfen Sie den Schalter der Steuerkarte: <b>unten</b>.</li>\n', "")
        self.faute("de/materiel.*structure différente du français")

    def test_figure_changee_dans_une_traduction(self):
        self.remplacer("chapitres/en/materiel.html", 'src="cable"', 'src="chaine"')
        self.faute("en/materiel.*structure différente")

    def test_francais_reste(self):
        self.remplacer("chapitres/it/materiel.html", "Spiegano molti guasti", "Ils expliquent beaucoup de pannes avec les palettes")
        self.faute("it/materiel.*français resté")

    def test_allemand_de_suisse(self):
        for mauvais, motif in (("Grüsse", None), ("Grüße", "ß"), ("« Netz »", "guillemets"), ("Prüfe dein Kabel", "tutoiement")):
            with self.subTest(mauvais):
                trouve = controles.ecriture(f"<p>{mauvais}</p>", "de")
                self.assertEqual(bool(trouve), motif is not None, trouve)
                if motif:
                    self.assertIn(motif, trouve[0])

    def test_guillemets_anglais(self):
        self.assertTrue(controles.ecriture("<p>Click «Connect»</p>", "en"))

    def test_confidentialite(self):
        for texte in ("C:\\Users\\moi\\AppData", "voir docs/plan.pdf", "catalogue/gare.json", "réf. 0123.045"):
            with self.subTest(texte):
                self.assertTrue(controles.ecriture(f"<p>{texte}</p>", "fr"))
        self.assertEqual(controles.ecriture("<p>%APPDATA%\\FlapFlap, 8 à 12, 0.8.0, 14:32</p>", "fr"), [])

    def test_nom_d_une_personne(self):
        nom = controles.auteur()
        if not nom:
            self.skipTest("git sans user.name")
        self.remplacer("chapitres/fr/materiel.html", "Ils expliquent", f"{nom} dit qu'ils expliquent")
        self.faute("nom d'une personne")

    def test_balises(self):
        for source, motif in (("<remarqe>x</remarqe>", "inconnue"), ("<ol><li>x</ol>", "ne ferme pas"), ("<p><b>x</p>", "ne ferme pas"), ("<ul><li>x</li>", "jamais fermée")):
            with self.subTest(source):
                self.assertTrue(any(motif in f for f in controles.Balises(source).fautes))

    def test_cle_de_l_application_absente(self):
        self.remplacer("chapitres/fr/materiel.html", "ui:liaison.connecter}", "ui:liaison.conecter}")
        self.faute(r"clé absente de app/i18n/fr.json : liaison.conecter")

    def test_parametre_oublie(self):
        self.remplacer("chapitres/fr/materiel.html", "ui:liaison.connecter}", "ui:liaison.connecte}")
        self.faute(r"paramètre à donner")

    def test_palette_inconnue(self):
        self.remplacer("chapitres/fr/materiel.html", "Ils expliquent", "{{palette:via1:99}}")
        self.faute("Palette inconnue")

    def test_renvoi_inconnu(self):
        self.remplacer("chapitres/fr/materiel.html", "[[fig:chaine]]", "[[fig:chaines]]")
        self.faute("renvoi inconnu")

    def test_figure_en_double(self):
        self.remplacer("chapitres/fr/materiel.html", 'src="cable"', 'src="chaine"')
        self.faute("« chaine » déjà employée")

    def test_schema_absent_ou_illisible(self):
        self.remplacer("schemas/cable.svg", "</svg>", "")
        (self.ici / "schemas/chaine.svg").unlink()
        self.faute("cable.svg : XML invalide")
        self.faute("Schéma absent : schemas/chaine.svg")

    def test_texte_de_schema_absent_dans_une_langue(self):
        f = self.ici / "schemas/textes.json"
        textes = faire_pdf.lire_json(f)
        del textes["cable"]["masse"]["it"]
        f.write_text(faire_pdf.json.dumps(textes, ensure_ascii=False), encoding="utf-8")
        self.faute("cable.masse absent en it")

    def test_chapitre_hors_du_plan(self):
        (self.ici / "chapitres/fr/oublie.html").write_text("<chapitre sous=''>", encoding="utf-8")
        self.faute("oublie.html : absent de plan.json")

    def test_ce_qui_manque_arrete_la_version_finale(self):
        self.remplacer("chapitres/fr/materiel.html", '<h2 id="cable">', '<vue src="essai" alt="Essai">Essai.</vue>\n<h2 id="cable">')
        (self.ici / "chapitres/fr/panneau.html").unlink()
        manuel = self.lire(langues=("fr",), chapitres=(CHAPITRE, "panneau"))
        manques = "\n".join(manuel.manques)
        self.assertIn("capture à faire : images/fr/essai.png", manques)
        self.assertIn("chapitre à écrire : chapitres/fr/panneau.html", manques)

    def test_numeros_des_figures_dans_l_ordre(self):
        """Une capture placée avant un schéma a un numéro plus petit."""
        self.remplacer("chapitres/fr/materiel.html", '<h2 id="hors-tension">', '<vue src="essai" alt="Essai">Première.</vue>\n<h2 id="hors-tension">')
        manuel = self.lire(langues=("fr",))
        self.assertEqual([f["numero"] for f in manuel.figures["fr"]], [f"4.{n}" for n in range(1, 7)])
        self.assertEqual(manuel.figures["fr"][0]["titre"], "Première.")

    def test_titre_de_figure_jusqu_au_bout(self):
        """« svpl. » entre guillemets ne finit pas la phrase dans la liste des figures."""
        self.remplacer("chapitres/fr/materiel.html", '<h2 id="hors-tension">', '<vue src="essai" alt="Essai">« Ici » et « là. », tout au bleu. Suite.</vue>\n<h2 id="hors-tension">')
        self.assertEqual(self.lire(langues=("fr",)).figures["fr"][0]["titre"], "« Ici » et « là. », tout au bleu.")

    def test_typographie(self):
        for avant, apres in (
            ("<b>Réparer…</b>. La suite", "<b>Réparer…</b> La suite"),
            ("l'adresse …. Rien", "l'adresse … Rien"),
            ("<code>sauvegarde-….txt</code>.", "<code>sauvegarde-….txt</code>."),
            ("Le COTAP-I.", 'Le <span class="lie">COTAP-I</span>.'),
        ):
            self.assertEqual(faire_pdf.typographie(avant, "fr"), apres)

    def test_singulier(self):
        for n, attendu in (("1", "1 écart —"), ("3", "3 écarts —")):
            manuel = faire_pdf.Manuel(("fr",), [CHAPITRE], True, self.ici)
            self.assertIn(attendu, manuel.substituer(f"{{{{ui:relu.ecarts|n={n}|liste=x}}}}", "fr", "essai"))

    def test_reperes_par_cle(self):
        """L'ordre de la légende donne les numéros ; un repère reste dans le cadre."""
        legende = '<reperes vue="essai"><li cle="b">Bleu.</li><li cle="a" cote="droite">Autre.</li></reperes>'
        self.remplacer("chapitres/fr/materiel.html", '<h2 id="cable">', f'<vue src="essai" alt="Essai">Essai.</vue>\n{legende}\n<h2 id="cable">')
        manuel = self.lire(langues=("fr",))
        self.assertEqual(manuel.fautes, [])
        self.assertIn("repères à faire : images/fr/essai.json", manuel.manques)
        images = self.ici / "images/fr"
        images.mkdir(parents=True)
        (images / "essai.png").touch()
        places = images / "essai.json"
        places.write_text('{"reperes": {"a": [500, 300, 80, 30], "b": [0, 40, 10, 10]}}', encoding="utf-8")
        self.assertEqual(self.lire(langues=("fr",)).fautes, [])
        self.assertIn('<i style="--a:18;--b:49">1</i><i style="--a:594;--b:315">2</i>', self.page)
        self.assertIn("<li><i>1</i>Bleu.</li><li><i>2</i>Autre.</li>", self.page)
        places.write_text('{"reperes": {"b": [0, 40, 10, 10]}}', encoding="utf-8")
        self.faute("repère « a » absent de images/fr/essai.json", langues=("fr",))
        self.remplacer("chapitres/fr/materiel.html", '<vue src="essai" alt="Essai">Essai.</vue>', "")
        self.faute('<reperes vue="essai"> sans <vue>', langues=("fr",))

    def test_version_de_l_application(self):
        manuel = faire_pdf.Manuel(("fr",), [CHAPITRE], True, self.ici)
        for cargo, attendu in ((f'version = "{faire_pdf.VERSION}"', False), ('version = "0.1.0"', True)):
            manuel.cargo, manuel.manques = cargo, []
            controles.sources(manuel)
            self.assertEqual(any("version" in m for m in manuel.manques), attendu)


class MiseEnPage(Copie):
    def mesures(self) -> str:
        manuel = self.lire(langues=("fr",))
        self.assertEqual(manuel.fautes, [])
        return "\n".join(faire_pdf.mesurer(self.page, self.ici))

    def test_rien_ne_deborde(self):
        self.assertEqual(self.mesures(), "")

    def test_schema_trop_petit_pour_son_texte(self):
        f = self.ici / "schemas/textes.json"
        textes = faire_pdf.lire_json(f)
        textes["cable"]["masse"]["fr"] = "Masse commune aux deux appareils, reliée au milieu de chaque prise et au châssis"
        textes["cable"]["g2"] = "Anticonstitutionnellement"
        f.write_text(faire_pdf.json.dumps(textes, ensure_ascii=False), encoding="utf-8")
        self.remplacer("schemas/cable.svg", '<texte cle="reponses" x="180"', '<texte cle="reponses" x="500"')
        self.remplacer("schemas/cable.svg", '<texte cle="db9" x="0" y="0"', '<texte cle="db9" x="300" y="59"')
        mesures = self.mesures()
        for motif in ("cable.masse .* trop haut", "cable.g2 .* mot trop long", "cable.g2 .* texte coupé au bord", "cable.reponses .* hors du dessin", "cable.db9 .* texte sur"):
            self.assertRegex(mesures, motif)

    def test_tableau_plus_large_que_la_page(self):
        self.remplacer("chapitres/fr/materiel.html", "Déjà câblés", '<span class="sim">' + "trop long " * 16 + "</span> Déjà câblés")
        self.assertIn("trop large", self.mesures())

    def fabriquer(self, lignes: int) -> tuple[faire_pdf.Manuel, bytes]:
        f = self.ici / "chapitres/fr/materiel.html"
        f.write_text('<chapitre sous="Essai.">\n<h2 id="un">Un</h2>\n' + "<p>Une ligne.</p>\n" * lignes, encoding="utf-8")
        manuel = self.lire(langues=("fr",))
        return manuel, faire_pdf.fabriquer(manuel)

    def test_page_presque_vide(self):
        manuel, pdf = self.fabriquer(37)
        creuses = controles.pages_creuses(pdf)
        self.assertEqual(creuses, [manuel.pages["fr.materiel"] + 1])
        self.assertEqual(manuel.serres, {}, "resserrer ne suffisait pas : espacement normal")

    def test_chapitre_qui_deborde_de_peu(self):
        manuel, pdf = self.fabriquer(30)
        self.assertEqual(controles.pages_creuses(pdf), [])
        self.assertGreater(manuel.serres["fr.materiel"], 0)

    def test_langue_sur_une_page_impaire(self):
        manuel = self.lire(langues=("fr", "de"))
        faire_pdf.fabriquer(manuel)
        self.assertEqual([manuel.pages[l] % 2 for l in ("fr", "de")], [1, 1])

    def test_signets(self):
        manuel, pdf = self.fabriquer(37)
        page = manuel.page(set())
        self.assertEqual(controles.signets(page, pdf), [])
        self.assertIn("signets : ", controles.signets(page + "<h4>Titre de trop</h4>", pdf)[0])

    def test_signet_double_en_haut_d_une_page(self):
        self.remplacer("style.css", "margin:0 0 .4mm; padding-top:1mm;", "margin:0 0 .4mm;")
        manuel, pdf = self.fabriquer(30)
        self.assertIn("Avant de commencerAvant de commencer", controles.signets(manuel.page(set()), pdf)[0])


class MorceauxDeMessages(unittest.TestCase):
    """Un morceau de message, au milieu d'une phrase, ne peut pas passer par sa
    clé. Il doit rester dans un texte de l'application et dans le manuel."""

    MORCEAUX = (
        "Impossible d'ouvrir COM",
        "Non pris en charge",
        "Réparation relue et juste",
        "Rien n'a été écrit",
        "Tableau trouvé à l'adresse",
        "aucun tableau choisi",
        "mauvaise gare, ou mauvais type ?",
    )

    def test_morceaux(self):
        textes = json.loads((ICI.parents[1] / "app/i18n/fr.json").read_text(encoding="utf-8"))
        messages = json.dumps(textes, ensure_ascii=False).replace("{port}", "COM")
        manuel = "".join(f.read_text(encoding="utf-8") for f in (ICI / "chapitres/fr").glob("*.html"))
        for morceau in self.MORCEAUX:
            with self.subTest(morceau):
                self.assertIn(morceau, messages)
                self.assertIn(f"« {morceau}", manuel)


if __name__ == "__main__":
    unittest.main()
