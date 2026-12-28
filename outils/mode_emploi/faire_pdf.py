"""Fabrique MODE_EMPLOI.pdf (racine du dépôt), en quatre langues.

    py outils/mode_emploi/faire_pdf.py                       les quatre langues
    py outils/mode_emploi/faire_pdf.py --langue fr --brouillon --sortie essai.pdf
    py outils/mode_emploi/faire_pdf.py --schemas --brouillon --sortie schemas.pdf

Sources, à côté de ce fichier :
    plan.json               parties, chapitres, ordre et titres dans les quatre langues
    textes.json             mots communs (« Chapitre », « Danger »…), couverture, garde
    chapitres/<langue>/     un fichier par chapitre, nommé comme son identifiant
    schemas/*.svg           un dessin par schéma ; ses textes sont dans schemas/textes.json
    images/<langue>/*.png   captures de 1100 x 700 ; .json : place des repères (outils/captures.ps1)
    gabarits/, style.css    pages communes et apparence

Le HTML des chapitres est ordinaire, avec ces raccourcis :
    <chapitre sous="…">                 en-tête (numéro et titre viennent de plan.json)
    <h2 id="…">, <h3>                   section numérotée, sous-section
    <danger titre="…">…</danger>        aussi <avertissement>, <attention>, <remarque>
    <avant>, <voir>, <sinon>            « Avant de commencer », « Ce que tu dois voir », « Sinon »
    <schema src="…" alt="…">légende</schema>
    <vue src="…" x= y= w= h= …>légende</vue>      capture recadrée (voir vue())
    <reperes vue="…"><li cle="…" [cote="haut"]>…</li></reperes>  sa légende numérotée
    <idx t="…"/>                        entrée d'index ; <palettes/>, <liste-figures/>, <liste-index/>
    [[id]]  [[id|page]]  [[fig:nom]]    renvois : « chapitre 5, page 23 », « figure 4.2 »
    [[id|titre]]                        ligne « 5  Installer FlapFlap  23 »
    {{ui:cle}}  {{ui:cle|port=COM3}}    texte de l'application (app/i18n/<langue>.json)
    {{touches:cle}}  {{t:cle}}          raccourci clavier, mot commun
    {{palette:via2:3}}  {{VERSION}}     texte imprimé d'une palette, version
    {{octet:via2:3}}  {{signe:via2:3}}  code de cette palette dans le message

Rien n'est recopié à la main : numéros, sommaire, pages des renvois, libellés de
l'application et textes des palettes. Les pages sont lues dans le PDF que vient
d'écrire le navigateur, puis le PDF est refait jusqu'à ce qu'elles ne bougent
plus. Impression par Edge ou Chrome, sans fenêtre et avec un profil temporaire.

--brouillon : une capture ou un chapitre absent n'arrête pas la fabrication. Les
autres fautes (renvoi cassé, texte qui déborde, clé inconnue…) l'arrêtent toujours.
"""

import argparse
import html
import json
import os
import re
import subprocess
import sys
import tempfile
import unicodedata
import xml.etree.ElementTree as ET
from pathlib import Path

import controles

VERSION = "0.8.1"  # version que le texte décrit
ICI = Path(__file__).resolve().parent
RACINE = ICI.parent.parent
SORTIE = RACINE / "MODE_EMPLOI.pdf"
LANGUES = ("fr", "de", "it", "en")
COULEURS = {"fr": "#2d327d", "de": "#7a1f3d", "it": "#1f6b45", "en": "#8f4700"}
NOTES = ("danger", "avertissement", "attention", "remarque")
CADRES = ("avant", "voir", "sinon")
UNITE_MM = 174 / 700  # schémas : 700 unités = largeur du texte, donc mêmes traits partout
DEMI_REPERE = 18  # rayon d'un repère sur une capture pleine largeur, en pixels de la capture
# centre d'un repère, à côté de l'élément (x, y, l, h) pour ne rien cacher
COTES = {
    "coin": lambda x, y, l, h: (x - 6, y - 6),
    "haut": lambda x, y, l, h: (x + l / 2, y - 14),
    "bas": lambda x, y, l, h: (x + l / 2, y + h + 14),
    "gauche": lambda x, y, l, h: (x - 14, y + h / 2),
    "droite": lambda x, y, l, h: (x + l + 14, y + h / 2),
}
NAVIGATEURS = [
    Path(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
    Path(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
]
INSECABLE = "\u00a0"
REPERE = re.compile(r'<li cle="([\w-]+)"(?: cote="(\w+)")?>')


def attributs(texte: str) -> dict[str, str]:
    return dict(re.findall(r'([\w-]+)="([^"]*)"', texte))


def sans_balises(texte: str) -> str:
    return re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", "", texte))).strip()


def lire_json(chemin: Path) -> dict:
    return json.loads(chemin.read_text(encoding="utf-8"))


def css_texte(texte: str) -> str:
    return '"' + texte.replace("\\", "\\\\").replace('"', '\\"') + '"'


class Manuel:
    """Les sources, les fautes trouvées et la page assemblée."""

    def __init__(self, langues=LANGUES, chapitres=None, brouillon=False, ici: Path = ICI, racine: Path = RACINE):
        self.ici, self.brouillon, self.langues, self.version = ici, brouillon, tuple(langues), VERSION
        self.ui = {l: lire_json(racine / f"app/i18n/{l}.json") for l in self.langues}
        self.tables = lire_json(racine / "app/tables/flapflap.json")
        self.cargo = (racine / "app/Cargo.toml").read_text(encoding="utf-8")
        self.parties = lire_json(ici / "plan.json")["parties"]
        self.textes = lire_json(ici / "textes.json")
        self.textes_schemas = lire_json(ici / "schemas/textes.json")
        self.fautes: list[str] = []  # arrêtent toujours
        self.manques: list[str] = []  # tolérés par --brouillon
        self.plan: list[dict] = []  # chapitres dans l'ordre, avec leur numéro
        self.sources: dict[tuple[str, str], str] = {}
        self.reperes: dict[str, dict] = {}  # ancre -> {numero, titre, genre}
        self.figures: dict[str, list[dict]] = {l: [] for l in self.langues}
        self.index: dict[str, list[tuple[str, str]]] = {l: [] for l in self.langues}
        self.pages: dict[str, int] = {}
        self.serres: dict[str, int] = {}  # chapitre -> 1 ou 2, voir resserrer()
        self._lire(chapitres)

    # ---------------------------------------------------------------- sources

    def _lire(self, choisis) -> None:
        rang = annexe = 0
        for n, partie in enumerate(self.parties):
            for ch in partie["chapitres"]:
                if partie.get("annexes"):
                    annexe += 1
                    numero = chr(64 + annexe)
                else:
                    rang += 1
                    numero = str(rang)
                self.plan.append({**ch, "numero": numero, "partie": n})
        connus = {c["id"] for c in self.plan}
        for ident in choisis or ():
            if ident not in connus:
                self.fautes.append(f"--chapitres : « {ident} » n'est pas dans plan.json")
        for langue in self.langues:
            for f in sorted((self.ici / "chapitres" / langue).glob("*.html")):
                if f.stem not in connus:
                    self.fautes.append(f"chapitres/{langue}/{f.name} : absent de plan.json")
            for ch in self.plan:
                if not ch["titre"].get(langue):
                    self.fautes.append(f"plan.json : « {ch['id']} » sans titre en {langue}")
                if choisis and ch["id"] not in choisis:
                    continue
                f = self.ici / "chapitres" / langue / f"{ch['id']}.html"
                if f.exists():
                    self.sources[langue, ch["id"]] = re.sub(r"<!--.*?-->", "", f.read_text(encoding="utf-8"), flags=re.S)
                else:
                    self.manques.append(f"chapitre à écrire : chapitres/{langue}/{ch['id']}.html")

    def mot(self, cle: str, langue: str) -> str:
        texte = self.textes.get(cle, {}).get(langue)
        if texte is None:
            self.fautes.append(f"textes.json : « {cle} » absent en {langue}")
            return cle
        return texte

    def palette(self, module: str, position: str) -> str:
        for champ in self.tables["champs"]:
            if champ["cle"] == module and position in champ["textes"]:
                return champ["textes"][position]
        self.fautes.append(f"Palette inconnue : {module} n° {position}")
        return "?"

    def code(self, module: str, position: str) -> str:
        """Caractère qui désigne une palette dans le message."""
        champ = next(c for c in self.tables["champs"] if c["cle"] == module)
        return self.tables["codes"][str(champ["positions"])][int(position)]

    def substituer(self, texte: str, langue: str, ou: str) -> str:
        """Remplace {{…}} ; dans une balise (attribut), sans HTML ajouté."""

        def valeur(m: re.Match, riche: bool) -> str:
            genre, _, reste = m[1].partition(":")
            if genre == "VERSION":
                return VERSION
            if genre == "t":
                return self.substituer(self.mot(reste, langue), langue, ou)
            if genre == "palette":
                module, _, position = reste.partition(":")
                imprime = html.escape(self.palette(module, position))
                return f'<span class="plq" translate="no">{imprime}</span>' if riche else imprime
            if genre in ("octet", "signe"):
                code = self.code(*reste.split(":"))
                return f"{ord(code):02X}" if genre == "octet" else html.escape(code) if code != " " else "\u2423"
            if genre in ("ui", "touches"):
                cle, *params = reste.split("|")
                trouve = self.ui[langue].get(cle)
                if trouve is None:
                    self.fautes.append(f"{ou} : clé absente de app/i18n/{langue}.json : {cle}")
                    return cle
                if isinstance(trouve, dict):
                    trouve = trouve["one" if "n=1" in params else "other"]
                for p in params:
                    nom, _, v = p.partition("=")
                    trouve = trouve.replace("{" + nom + "}", v)
                if re.search(r"\{\w", trouve):
                    self.fautes.append(f"{ou} : paramètre à donner pour {{{{ui:{cle}}}}} : {trouve}")
                if genre == "touches":
                    return " ".join(f"<kbd>{html.escape(k)}</kbd>" for k in trouve.split("+"))
                return html.escape(trouve.strip(), quote=False).replace("\n\n", "<br>")
            self.fautes.append(f"{ou} : raccourci inconnu {{{{{m[1]}}}}}")
            return "?"

        morceaux = re.split(r"(<[^>]+>)", texte)
        for i, morceau in enumerate(morceaux):
            morceaux[i] = re.sub(r"\{\{([^{}]+)\}\}", lambda m, r=not i % 2: valeur(m, r), morceau)
        return "".join(morceaux)

    # ---------------------------------------------------------------- schémas

    def schema(self, nom: str, langue: str, alt: str = "") -> str:
        """Le dessin, ses textes dans la langue demandée. Dans le SVG :

        <texte cle= x= y= l= h= c="fort c m"/>   texte qui passe à la ligne dans sa boîte
        <boite cle= x= y= l= h= c="appareil"/>   rectangle et son texte
        <volet x= y= l= h= [c=]/>                palette, avec sa charnière
        <rep n= x= y=/>                          repère numéroté"""
        f = self.ici / "schemas" / f"{nom}.svg"
        if not f.exists():
            self.fautes.append(f"Schéma absent : schemas/{nom}.svg")
            return ""
        svg = f.read_text(encoding="utf-8")
        try:
            ET.fromstring(svg)
        except ET.ParseError as e:
            self.fautes.append(f"schemas/{nom}.svg : XML invalide ({e})")
            return ""
        svg = re.sub(r"<!--.*?-->", "", svg, flags=re.S)
        textes = self.textes_schemas.get(nom, {})

        def texte(a: dict[str, str], marge: float = 0) -> str:
            contenu = textes.get(a["cle"], self.textes_schemas["_commun"].get(a["cle"], {}))
            # un texte seul vaut pour les quatre langues (numéros, inscriptions du matériel)
            contenu = contenu if isinstance(contenu, str) else contenu.get(langue)
            if contenu is None:
                self.fautes.append(f"schemas/textes.json : {nom}.{a['cle']} absent en {langue}")
                contenu = a["cle"]
            contenu = self.substituer(contenu, langue, f"schéma {nom}")
            contenu = typographie(contenu, langue)
            x, y, l, h = (float(a[k]) for k in "xylh")
            return (
                f'<foreignObject x="{x + marge:g}" y="{y:g}" width="{l - 2 * marge:g}" height="{h:g}">'
                f'<div class="t {a.get("c", "")}" data-t="{nom}.{a["cle"]}"><p>{contenu}</p></div></foreignObject>'
            )

        def macro(m: re.Match) -> str:
            a = attributs(m[2])
            if m[1] == "texte":
                return texte(a)
            if m[1] == "rep":
                x, y = float(a["x"]), float(a["y"])
                return f'<g class="rep"><circle cx="{x:g}" cy="{y:g}" r="9.5"/><text x="{x:g}" y="{y + 4.2:g}">{a["n"]}</text></g>'
            x, y, l, h = (float(a[k]) for k in "xylh")
            if m[1] == "volet":
                milieu = y + h / 2
                return (
                    f'<g class="volet {a.get("c", "")}"><rect x="{x:g}" y="{y:g}" width="{l:g}" height="{h:g}" rx="2"/>'
                    f'<path d="M{x:g} {milieu:g}h{l:g}"/></g>'
                )
            genre = a.get("c", "")
            cadre = f'<rect class="b {genre}" x="{x:g}" y="{y:g}" width="{l:g}" height="{h:g}" rx="{a.get("r", "4")}"/>'
            return cadre + (texte({**a, "c": "c m " + genre}, 6 if l > 40 else 2) if "cle" in a else "")

        svg = re.sub(r"<(texte|rep|volet|boite)\s([^>]*)/>", macro, svg)
        entete = re.search(r"<svg [^>]*>", svg)[0]
        largeur = float(re.search(r'viewBox="0 -?\d+ ([\d.]+) ([\d.]+)"', entete)[1])
        vue_box = re.search(r'viewBox="[^"]+"', entete)[0]
        return svg[svg.index("<svg") :].replace(
            entete,
            f'<svg class="s" data-nom="{nom}" {vue_box} style="width:{largeur * UNITE_MM:.2f}mm" role="img" aria-label="{alt}">',
            1,
        )

    def figure(self, langue: str, ch: dict, ident: str, corps: str, legende: str, classe: str = "", style: str = "") -> str:
        if not legende:
            return f'<figure class="{classe}"{style}>{corps}</figure>'
        rang = 1 + sum(1 for f in self.figures[langue] if f["chapitre"] == ch["id"])
        numero = f"{ch['numero']}.{rang}"
        ancre = f"{langue}.fig.{ident}"
        if ancre in self.reperes:
            self.fautes.append(f"{langue}/{ch['id']} : figure « {ident} » déjà employée")
        self.reperes[ancre] = {"genre": "figure", "numero": numero, "titre": sans_balises(legende)}
        self.figures[langue].append({"ancre": ancre, "chapitre": ch["id"], "numero": numero, "titre": re.split(r"(?<=[.?!]) (?!»)|\[\[", sans_balises(legende))[0]})
        return (
            f'<figure class="{classe}" id="{ancre}"{style}>{corps}<figcaption><b>{self.mot("figure", langue)} {numero}</b>'
            f"<span>{legende}</span></figcaption></figure>"
        )

    def vue(self, langue: str, ch: dict, a: dict[str, str], legende: str, cles: list[tuple[str, str]]) -> str:
        """Capture 1100 x 700 recadrée en (x, y, w, h), avec repères et légende.

        larg : largeur sur la page, en % ; alt : description pour les lecteurs d'écran.
        cles : repères numérotés, dans l'ordre de <reperes>. Leur place est lue dans
        images/<langue>/<nom>.json : les boutons bougent d'une langue à l'autre."""
        nom, style = f"images/{langue}/{a['src']}.png", f' style="width:{a.get("larg", "100")}%"'
        x, y, w, h = (int(a.get(k, d)) for k, d in (("x", 0), ("y", 31), ("w", 1100), ("h", 669)))
        cadre = f"--x:{x};--y:{y};--w:{w};--h:{h}"
        points, places = [], self.ici / nom.replace(".png", ".json")
        if cles and not places.exists():
            self.manques.append(f"repères à faire : {nom.replace('.png', '.json')}")
        elif cles:
            lus = json.loads(places.read_text(encoding="utf-8-sig"))["reperes"]
            for cle, cote in cles:
                if cle not in lus:
                    self.fautes.append(f"{langue}/{ch['id']} : repère « {cle} » absent de {nom.replace('.png', '.json')}")
                    continue
                a_x, a_y = COTES[cote](*lus[cle])
                points.append((min(max(a_x, x + DEMI_REPERE), x + w - DEMI_REPERE), min(max(a_y, y + DEMI_REPERE), y + h - DEMI_REPERE)))
        reperes = "".join(f'<i style="--a:{px:g};--b:{py:g}">{n}</i>' for n, (px, py) in enumerate(points, 1))
        if (self.ici / nom).exists():
            corps = f'<div class="vue" role="img" aria-label="{a["alt"]}" style="{cadre};background-image:url({nom})">{reperes}</div>'
        else:
            self.manques.append(f"capture à faire : {nom}")
            corps = f'<div class="vue a-faire" style="{cadre}"><p>{self.mot("capture_a_faire", langue)}<br><code>{nom}</code></p></div>'
        return self.figure(langue, ch, a.get("id", a["src"]), corps, legende, "capture", style)

    # ---------------------------------------------------------------- chapitres

    def liste_palettes(self, langue: str) -> str:
        """Numéro et texte de chaque palette imprimée, par module ; les
        obsolètes ont un signe et un mot, lisibles en noir et blanc."""
        blocs = []
        for rang, champ in enumerate(self.tables["champs"]):
            if champ["cle"] in ("heure", "minute"):
                continue  # décrits par une phrase dans la page
            obsoletes = set(self.tables["obsoletes"][champ["cle"]])
            lignes = "".join(
                f'<li{" class=obs" if int(n) in obsoletes else ""}><b>{n}</b><span class="plq" translate="no">{html.escape(texte)}</span>'
                + (f'<em>{self.ui[langue]["palette.obsolete"]}</em>' if int(n) in obsoletes else "")
                + "</li>"
                for n, texte in champ["textes"].items()
            )
            titre = f'{self.ui[langue]["module." + champ["cle"]]} <small>{self.mot("rouleau", langue).format(adresse=f"{rang:03d}", positions=champ["positions"])}</small>'
            blocs.append(f'<div class="rouleau"><p class="tete">{titre}</p><ol>{lignes}</ol></div>')
        return "".join(blocs)

    def chapitre(self, langue: str, ch: dict, premier: bool) -> str:
        """Chapitre complet, avant les renvois."""
        ou = f"{langue}/{ch['id']}"
        ancre, etat = f"{langue}.{ch['id']}", {"section": 0}
        corps = self.substituer(self.sources[langue, ch["id"]], langue, ou)
        titre = ch["titre"][langue]
        self.reperes[ancre] = {"genre": "chapitre", "numero": ch["numero"], "titre": titre}

        def note(m: re.Match) -> str:
            a, genre = attributs(m[2]), m[1]
            if genre in CADRES:
                return f'<div class="cadre {genre}"><p class="mot">{a.get("titre") or self.mot(genre, langue)}</p>{m[3]}</div>'
            intitule = f'<b>{a["titre"]}</b>' if a.get("titre") else ""
            return (
                f'<div class="note {genre}" role="note"><p class="mot"><svg class="picto" aria-hidden="true"><use href="#p-{genre}"/></svg>'
                f'<strong>{self.mot(genre, langue)}</strong>{intitule}</p><div class="corps">{m[3]}</div></div>'
            )

        def section(m: re.Match) -> str:
            etat["section"] += 1
            numero = f"{ch['numero']}.{etat['section']}"
            ident = f"{ancre}.{attributs(m[1]).get('id', etat['section'])}"
            self.reperes[ident] = {"genre": "section", "numero": numero, "titre": sans_balises(m[2])}
            return f'<h4 id="{ident}"><span>{numero}{INSECABLE}</span>{m[2]}</h4>'

        def entree(m: re.Match) -> str:
            ident = f"{langue}.idx.{len(self.index[langue]) + 1}"
            self.index[langue].append((attributs(m[1])["t"], ident))
            return f'<a class="idx" id="{ident}"></a>'

        def figure(m: re.Match) -> str:
            a, legende = attributs(m[2]), m[3].strip()
            if m[1] == "vue":
                return self.vue(langue, ch, a, legende, cles_vues.pop(a["src"], []))
            principe = "" if a.get("principe") == "non" or not legende else f' <em>{self.mot("principe", langue)}</em>'
            return self.figure(langue, ch, a.get("id", a["src"]), self.schema(a["src"], langue, a["alt"]), legende + principe, "dessin")

        cles_vues: dict[str, list[tuple[str, str]]] = {}

        def legende_reperes(m: re.Match) -> str:
            cles = cles_vues.setdefault(attributs(m[1])["vue"], [])

            def ligne(li: re.Match) -> str:
                cles.append((li[1], li[2] or "coin"))
                return f"<li><i>{len(cles)}</i>"

            return f'<ul class="reperes colonnes">{re.sub(REPERE, ligne, m[2])}</ul>'

        def tableau(m: re.Match) -> str:
            # un tableau court ne se coupe jamais
            court = m[0].count("<tr") <= 9
            return m[0].replace("<table", "<table data-court", 1) if court else m[0]

        corps = re.sub(rf"<({'|'.join(NOTES + CADRES)})([^>]*)>(.*?)</\1>", note, corps, flags=re.S)
        corps = re.sub(r"<reperes ([^>]*)>(.*?)</reperes>", legende_reperes, corps, flags=re.S)
        # schémas et captures ensemble : leurs numéros suivent l'ordre de la page
        corps = re.sub(r"<(schema|vue) ([^>]*)>(.*?)</\1>", figure, corps, flags=re.S)
        corps = re.sub(r"<h2([^>]*)>(.*?)</h2>", section, corps, flags=re.S)
        corps = corps.replace("<h3", "<h5").replace("</h3>", "</h5>")
        corps = re.sub(r"<idx ([^>]*)/>", entree, corps)
        # dans le titre : entre un titre et sa suite, une ancre les séparerait
        corps = re.sub(r'(</h[45]>)\s*((?:<a class="idx"[^>]*></a>\s*)+)', lambda m: m[2].strip() + m[1] + "\n", corps)
        corps = re.sub(r"<table.*?</table>", tableau, corps, flags=re.S)
        # une phrase qui annonce une figure, une liste ou un tableau reste avec
        annonce = r"<p>((?:(?!</p>).)*(?::</p>|</p>(?=\s*<(?:figure|table|ol|ul|div)\b)))"
        corps = re.sub(annonce, r'<p class="annonce">\1', corps, flags=re.S)
        if "<palettes/>" in corps:
            corps = corps.replace("<palettes/>", self.liste_palettes(langue))
        for nom in cles_vues:
            self.fautes.append(f"{ou} : <reperes vue=\"{nom}\"> sans <vue> du même nom")
        entete = re.search(r"<chapitre ([^>]*)>", corps)
        if not entete:
            self.fautes.append(f"{ou} : balise <chapitre> absente")
            return corps
        partie = self.parties[ch["partie"]]["titre"][langue]
        partie = f'<h2 class="partie">{partie}</h2>' if premier else f'<p class="partie">{partie}</p>'
        tete = (
            f'<header class="tete" id="{ancre}"><span class="num">{ch["numero"]}</span><div>{partie}<h3>{titre}</h3>'
            f'<p class="sous">{attributs(entete[1])["sous"]}</p></div>[[autres:{ch["id"]}]]</header>'
        )
        serre = self.serres.get(ancre, 0)
        return f'<article class="flux{" serre" * (serre > 0)}{" tres" * (serre > 1)}" lang="{langue}" style="page:{langue}-{ch["id"]}">' + corps.replace(entete[0], tete) + "</article>"

    # ---------------------------------------------------------------- assemblage

    def sommaire(self, langue: str) -> str:
        blocs = []
        for n, partie in enumerate(self.parties):
            lignes = []
            for ch in (c for c in self.plan if c["partie"] == n):
                ancre = f"{langue}.{ch['id']}"
                if (langue, ch["id"]) not in self.sources:
                    lignes.append(f'<li class="absent"><p><span class="num petit">{ch["numero"]}</span><b>{ch["titre"][langue]}</b><i>·</i></p></li>')
                    continue
                sections = "".join(
                    f'<a href="#{i}"><span>{r["numero"]}</span><b>{r["titre"]}</b><i>{self.pages.get(i, 0)}</i></a>'
                    for i, r in self.reperes.items()
                    if r["genre"] == "section" and i.startswith(ancre + ".")
                )
                lignes.append(
                    f'<li><p><a href="#{ancre}"><span class="num petit">{ch["numero"]}</span><b>{ch["titre"][langue]}</b>'
                    f"<i>{self.pages.get(ancre, 0)}</i></a></p>{sections}</li>"
                )
            blocs.append(f'<div class="som-partie"><p class="som-titre">{partie["titre"][langue]}</p><ul>{"".join(lignes)}</ul></div>')
        return "".join(blocs)

    def liste_figures(self, langue: str) -> str:
        return '<div class="liste-figures">' + "".join(
            f'<a href="#{f["ancre"]}"><span>{f["numero"]}</span><b>{html.escape(f["titre"])}</b><i>{self.pages.get(f["ancre"], 0)}</i></a>'
            for f in self.figures[langue]
        ) + "</div>"

    def liste_index(self, langue: str) -> str:
        """Entrées triées sans tenir compte des accents ni des majuscules."""

        def cle(t: str) -> str:
            return unicodedata.normalize("NFD", t.casefold()).encode("ascii", "ignore").decode()

        entrees: dict[str, dict[int, str]] = {}
        for terme, ancre in self.index[langue]:
            entrees.setdefault(terme, {}).setdefault(self.pages.get(ancre, 0), ancre)
        sortie, lettre = [], ""
        for terme in sorted(entrees, key=cle):
            if cle(terme)[:1].upper() != lettre:
                lettre = cle(terme)[:1].upper()
                sortie.append(f'<p class="lettre">{lettre}</p>')
            pages = ", ".join(f'<a href="#{a}">{p}</a>' for p, a in sorted(entrees[terme].items()))
            sortie.append(f'<p class="entree">{html.escape(terme)} <span>{pages}</span></p>')
        return f'<div class="index">{"".join(sortie)}</div>'

    def renvois(self, texte: str, langue: str) -> str:
        chapitres = {c["id"]: c for c in self.plan}

        def lien(m: re.Match) -> str:
            ident, _, forme = m[1].partition("|")
            if ident.startswith("autres:"):
                autres = [(l, f"{l}.{ident[7:]}") for l in self.langues if l != langue and (l, ident[7:]) in self.sources]
                liens = "".join(f'<a href="#{a}"><b>{l.upper()}</b> {self.mot("p", l)} {self.pages.get(a, 0)}</a>' for l, a in autres)
                return f'<nav class="autres">{liens}</nav>' if liens else ""
            if ident.startswith("n:"):  # numéro seul, dans n'importe quelle langue
                a = ident[2:]
                return f'<a href="#{a}">{self.pages.get(a, 0)}</a>' if a in self.langues or a in self.reperes else "\u2013"
            ancre = f"{langue}.fig.{ident[4:]}" if ident.startswith("fig:") else f"{langue}.{ident}"
            r = self.reperes.get(ancre)
            if r is None:
                ch = chapitres.get(ident.split(".")[0])
                if ch is None or (langue, ch["id"]) in self.sources:
                    self.fautes.append(f"{langue} : renvoi inconnu [[{m[1]}]]")
                    return "?"
                self.manques.append(f"{langue} : renvoi [[{m[1]}]] vers un chapitre absent")
                r, n = {"genre": "chapitre", "numero": ch["numero"]}, "\u2013"
            else:
                n = self.pages.get(ancre, 0)
            if forme == "titre":
                titre = r.get("titre") or chapitres[ident]["titre"][langue]
                return f'<a class="ligne" href="#{ancre}"><span>{r["numero"]}</span><b>{titre}</b><i>{n}</i></a>'
            genre = "annexe" if r["genre"] == "chapitre" and r["numero"].isalpha() else r["genre"]
            page, objet = f"{self.mot('page', langue)} {n}", f"{self.mot('r_' + genre, langue)} {r['numero']}"
            rendu = page if forme == "page" else objet if genre == "figure" else f"{objet}, {page}"
            return f'<a class="renvoi" href="#{ancre}">{rendu.replace(" ", INSECABLE)}</a>'

        return re.sub(r"\[\[([^\]]+)\]\]", lien, texte)

    def styles_pages(self) -> str:
        """Une page nommée par chapitre : titre courant et onglet de la langue."""
        regles = []
        for langue in self.langues:
            onglet = f"@top-right-corner{{content:{css_texte(langue.upper())};background:{COULEURS[langue]}}}"
            pied = f"@bottom-left{{content:{css_texte(f'FlapFlap {VERSION}  ·  ' + self.mot('titre', langue))}}}"
            pages = [(ch["id"], f"{ch['numero']}   {ch['titre'][langue]}") for ch in self.plan if (langue, ch["id"]) in self.sources]
            for ident, courant in [*pages, ("sommaire", self.mot("sommaire", langue)), ("notes", self.mot("notes", langue))]:
                regles.append(f"@page {langue}-{ident}{{@top-left{{content:{css_texte(courant)}}}{onglet}{pied}}}")
            regles.append(f"@page {langue}-garde{{{onglet}{pied}}}")
        return "\n".join(regles)

    def gabarit(self, nom: str, langue: str) -> str:
        texte = (self.ici / "gabarits" / f"{nom}.html").read_text(encoding="utf-8")
        texte = re.sub(r"<!--.*?-->", "", texte, flags=re.S)
        # {{t:cle@de}} : mot dans une langue précise, pour les pages communes
        texte = re.sub(r"\{\{t:(\w+)@(\w+)\}\}", lambda m: typographie(self.mot(m[1], m[2]), m[2]), texte)
        texte = re.sub(r"<schema ([^>]*)></schema>", lambda m: self.schema(attributs(m[1])["src"], langue, attributs(m[1]).get("alt", "")), texte)
        return self.substituer(texte, langue, f"gabarits/{nom}")

    def assembler(self) -> None:
        """Tout ce qui ne dépend pas des numéros de page."""
        self.reperes = {}
        self.figures = {l: [] for l in self.langues}
        self.index = {l: [] for l in self.langues}
        self.corps: dict[str, str] = {}
        for langue in self.langues:
            presents = [c for c in self.plan if (langue, c["id"]) in self.sources]
            vues: set[int] = set()
            corps = []
            for ch in presents:
                corps.append(self.chapitre(langue, ch, ch["partie"] not in vues))
                vues.add(ch["partie"])
            self.corps[langue] = "".join(corps)
        self.communs = "".join(self.gabarit(nom, "fr" if "fr" in self.langues else self.langues[0]) for nom in ("symboles", "couverture", "langues"))
        self.gardes = {l: self.gabarit("garde", l) for l in self.langues}

    def page(self, notes: set[str]) -> str:
        """La page complète avec les numéros de page connus. `notes` : langues
        précédées d'une page de notes, pour commencer sur une page impaire."""
        parties = []
        precedente = ""
        for langue in self.langues:
            if langue in notes and precedente:
                parties.append(f'<section class="notes" lang="{precedente}" style="page:{precedente}-notes"><p class="grand">{self.mot("notes", precedente)}</p><div class="lignes">{"<p></p>" * 25}</div></section>')
            plusieurs = sum(1 for l, _ in self.sources if l == langue) > 1
            texte = self.gardes[langue]
            if plusieurs:
                texte += (
                    f'<section class="sommaire" lang="{langue}" style="page:{langue}-sommaire"><p class="grand">{self.mot("sommaire", langue)}</p>'
                    f'<div class="som">{self.sommaire(langue)}</div></section>'
                )
            texte += self.corps[langue].replace("<liste-figures/>", self.liste_figures(langue)).replace("<liste-index/>", self.liste_index(langue))
            texte = self.renvois(texte, langue)
            parties.append(typographie(texte, langue))
            precedente = langue
        style = (self.ici / "style.css").read_text(encoding="utf-8")
        variables = "".join(f'[lang="{l}"]{{--langue:{COULEURS[l]}}}' for l in LANGUES)
        ancres = "".join(f'<a href="#{i}"></a>' for i in [*self.reperes, *self.langues, *(a for l in self.langues for _, a in self.index[l])])
        return (
            f'<!doctype html><html lang="{self.langues[0]}"><head><meta charset="utf-8"><title>FlapFlap {VERSION}</title>'
            f"<style>{style}\n{variables}\n{self.styles_pages()}</style></head><body>{self.renvois(self.communs, self.langues[0])}{''.join(parties)}"
            f"<nav hidden>{ancres}</nav></body></html>"
        )

    def planche(self, noms: list[str]) -> str:
        """Schémas dans toutes les langues, pour les regarder ; sans nom, tous."""
        self.sources = {}  # aucun chapitre assemblé : les renvois gardent leur numéro, sans page
        blocs = []
        for nom in noms or sorted(f.stem for f in (self.ici / "schemas").glob("*.svg")):
            for langue in self.langues:
                blocs.append(f'<section class="planche" lang="{langue}"><p><b>{nom}</b> {langue.upper()}</p>{self.renvois(self.schema(nom, langue), langue)}</section>')
        style = (self.ici / "style.css").read_text(encoding="utf-8")
        return f'<!doctype html><html lang="fr"><head><meta charset="utf-8"><title>Schémas</title><style>{style}</style></head><body>{self.gabarit("symboles", self.langues[0])}<main class="flux">{"".join(blocs)}</main></body></html>'


def typographie(texte: str, langue: str) -> str:
    """Espaces insécables, hors balises : nombres et unités partout ; en
    français, aussi avant : ; ? ! » et après «. COTAP-I ne se coupe pas, et un
    point ne suit pas « … », même derrière une balise fermante."""
    texte = re.sub(r"…((?:</(?:a|b|i|span)>)*)\.(?![\w.])", r"…\1", texte)
    morceaux = re.split(r"(<[^>]+>)", texte)
    for i in range(0, len(morceaux), 2):
        t = re.sub(r"(?<=\d) (?=(?:min|s|mm|V|mA|h|fils|broches)\b)", INSECABLE, morceaux[i])
        t = t.replace("PC RS232", f"PC{INSECABLE}RS232").replace("COTAP-I", '<span class="lie">COTAP-I</span>')
        if langue == "fr":
            t = re.sub(r" ([:;?!»%])", INSECABLE + r"\1", t)
            t = t.replace("« ", "«" + INSECABLE).replace("n° ", "n°" + INSECABLE)
        morceaux[i] = t
    return "".join(morceaux)


# -------------------------------------------------------------------- navigateur


def navigateur() -> Path:
    trouve = next((n for n in NAVIGATEURS if n.exists()), None)
    if trouve is None:
        raise SystemExit("Ni Edge ni Chrome : PDF non fabriqué.")
    return trouve


def lancer(page: str, options, ici: Path) -> bytes:
    """Ouvre la page sans fenêtre ; `options(profil, adresse)` rend la commande."""
    # à côté des images : les liens relatifs restent valables
    complete = ici / f"mode_emploi.{os.getpid()}.html"
    complete.write_text(page, encoding="utf-8")
    try:
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as profil:
            commande = [str(navigateur()), "--headless=new", "--disable-gpu", "--no-first-run", f"--user-data-dir={profil}"]
            fait = subprocess.run([*commande, *options(profil, complete.as_uri())], check=True, capture_output=True, timeout=300)
            neuf = Path(profil) / "mode_emploi.pdf"
            return neuf.read_bytes() if neuf.exists() else fait.stdout
    finally:
        complete.unlink()


def imprimer(page: str, ici: Path = ICI) -> bytes:
    pdf = lancer(
        page,
        lambda profil, adresse: ["--no-pdf-header-footer", "--generate-pdf-document-outline", f"--print-to-pdf={Path(profil) / 'mode_emploi.pdf'}", adresse],
        ici,
    )
    if not pdf.startswith(b"%PDF"):
        raise SystemExit("Le navigateur n'a pas écrit le PDF.")
    return pdf


def mesurer(page: str, ici: Path = ICI) -> list[str]:
    """Textes qui débordent ou se chevauchent, mesurés par le navigateur."""
    page = page.replace("</body>", f"<script>{controles.MESURE}</script></body>")
    sortie = lancer(page, lambda profil, adresse: ["--window-size=1400,2000", "--virtual-time-budget=20000", "--dump-dom", adresse], ici)
    trouve = re.search(r'<pre id="mesures">(.*?)</pre>', sortie.decode("utf-8", "replace"), re.S)
    if not trouve:
        raise SystemExit("Mesure des textes : le navigateur n'a rien rendu.")
    return json.loads(html.unescape(trouve[1]))


def resserrer(manuel: Manuel, creuses: list[int], figes: set[str]) -> bool:
    """Un chapitre qui déborde de quelques lignes sur une page de plus est
    resserré (style.css : .serre, puis .tres). Si cela ne lui ôte pas de page,
    il reprend son espacement normal. Vrai s'il faut réimprimer."""
    debuts = sorted((manuel.pages[a], a) for a, r in manuel.reperes.items() if r["genre"] == "chapitre")
    change = False
    for page in creuses:
        debut, ancre = max((d for d in debuts if d[0] <= page), default=(page, ""))
        if debut == page or ancre in figes:
            continue
        manuel.serres[ancre] = manuel.serres.get(ancre, 0) + 1
        if manuel.serres[ancre] > 2:
            del manuel.serres[ancre]
            figes.add(ancre)
        change = True
    return change


def fabriquer(manuel: Manuel) -> bytes:
    """Imprime jusqu'à ce que les numéros de page ne bougent plus."""
    notes: set[str] = set()
    figes: set[str] = set()
    for essai in range(1, 25):
        fautes, manques = list(manuel.fautes), list(manuel.manques)
        page = manuel.page(notes)
        if essai > 1:  # les mêmes fautes à chaque passage : comptées une fois
            manuel.fautes, manuel.manques = fautes, manques
        pdf = imprimer(page, manuel.ici)
        trouvees, total = controles.pages_du_pdf(pdf)
        absentes = [a for a in manuel.reperes if a not in trouvees]
        if absentes:
            raise SystemExit(f"Ancres absentes du PDF : {absentes[:8]}")
        # chaque langue commence sur une page impaire ; en décaler une décale les
        # suivantes, donc une seule à la fois
        paire = next((l for l in manuel.langues[1:] if trouvees[l] % 2 == 0), None)
        if trouvees == manuel.pages and paire is None:
            if resserrer(manuel, controles.pages_creuses(pdf), figes):
                manuel.assembler()
                continue
            print(f"{total} pages, {len(pdf)} octets, pages stables au passage {essai}")
            return pdf
        if paire:
            notes ^= {paire}
        manuel.pages = trouvees
    raise SystemExit("Les numéros de page ne se stabilisent pas.")


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    p = argparse.ArgumentParser(description="Fabrique le mode d'emploi en PDF.")
    p.add_argument("--langue", action="append", choices=LANGUES, help="une seule partie (répétable)")
    p.add_argument("--chapitres", help="identifiants séparés par des virgules")
    p.add_argument("--brouillon", action="store_true", help="accepte captures et chapitres absents")
    p.add_argument("--schemas", nargs="?", const="*", metavar="NOMS", help="planche de schémas, sans le manuel : tous, ou « face,module »")
    p.add_argument("--sortie", type=Path, help="fichier PDF (à la racine du dépôt sinon)")
    a = p.parse_args()
    partiel = a.brouillon or a.schemas or a.langue or a.chapitres
    if partiel and not a.sortie:
        p.error("--sortie est obligatoire avec --brouillon, --langue, --chapitres ou --schemas")
    langues = [l for l in LANGUES if not a.langue or l in a.langue]
    manuel = Manuel(langues, a.chapitres.split(",") if a.chapitres else None, a.brouillon)
    if a.schemas:
        page = manuel.planche([] if a.schemas == "*" else a.schemas.split(","))
        manuel.manques.clear()
    else:
        controles.sources(manuel)
        manuel.assembler()
        page = manuel.page(set())
    if not manuel.fautes:
        manuel.fautes += mesurer(page)
    for m in dict.fromkeys(manuel.manques):
        print("À compléter :", m)
    for f in dict.fromkeys(manuel.fautes):
        print("FAUTE :", f)
    if manuel.fautes or (manuel.manques and not a.brouillon):
        print("PDF non écrit.")
        return 1
    pdf = imprimer(page) if a.schemas else fabriquer(manuel)
    if not a.schemas:
        for faux in controles.signets(page, pdf):
            print("À regarder :", faux)
            if not a.brouillon:
                print("PDF non écrit.")
                return 1
        for creuse in controles.pages_creuses(pdf):
            print(f"À regarder : page {creuse} presque vide")
            if not a.brouillon:
                print("PDF non écrit.")
                return 1
    (a.sortie or SORTIE).write_bytes(pdf)
    print(a.sortie or SORTIE)
    return 0


if __name__ == "__main__":
    sys.exit(main())
