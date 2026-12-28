"""Contrôles de faire_pdf.py : sources, textes qui débordent, pages du PDF.

Chacun est essayé avec une faute volontaire dans test_mode_emploi.py."""

import html
import re
import subprocess
import zlib
from html.parser import HTMLParser
from itertools import pairwise

# --------------------------------------------------------------------- sources

NUMEROTE = re.compile(
    r"<(h2|h3|danger|avertissement|attention|remarque|avant|voir|sinon|schema|vue|table|tr|ol|ul|li|idx|reperes|palettes|liste-figures|liste-index)\b([^>]*)>"
)
# mots courants en français, qui n'existent pas dans l'autre langue
FRANCAIS = {
    "de": "les une avec pour dans est sont pas sur aux ou où tu ton ta tes le la et du au ce cette qui que",
    "it": "les une avec pour dans est sont pas sur aux ou où ton ta tes et du au ce cette des être très",
    "en": "les une avec dans est sont pas sur aux ou où tu ta tes le la et du au ce cette qui que des être très",
}
ETRANGER = {
    "de": [(r"ß", "« ß » : la Suisse écrit « ss »"), (r"«\s|\s»", "espace dans les guillemets"), (r"\b(?:du|dein|deine|deinen|dir)\b", "tutoiement")],
    "it": [(r"«\s|\s»", "espace dans les guillemets")],
    "en": [(r"[«»]", "guillemets français")],
}
CONFIDENTIEL = [
    (r"[A-Z]:\\Users\\", "chemin d'un dossier personnel"),
    (r"(?i)\bcatalogue/|\bdocs/", "nom d'un dossier privé"),
    (r"\b\d{4}[.-]\d{3}(?:[._-]\w+)+\b|\b\d{4}\.\d{3}\b", "référence de document ou de pièce"),
]


CONNUES = set(
    # balises du manuel (voir faire_pdf.py), puis balises HTML employées
    "chapitre danger avertissement attention remarque avant voir sinon schema vue reperes idx palettes liste-figures liste-index "
    "h2 h3 p ol ul li table thead tbody tr th td dl dt dd div span b em i code kbd br sub sup".split()
)
SEULES = {"br", "chapitre"}


class Balises(HTMLParser):
    """Balises inconnues, jamais fermées ou fermées dans le désordre : le
    navigateur les accepte en silence et la mise en page s'en ressent."""

    def __init__(self, source: str):
        super().__init__()
        self.ouvertes: list[tuple[str, int]] = []
        self.fautes: list[str] = []
        self.feed(source)
        self.fautes += [f"ligne {ligne} : <{nom}> jamais fermée" for nom, ligne in self.ouvertes]

    def handle_starttag(self, tag, attrs):
        if tag not in CONNUES:
            self.fautes.append(f"ligne {self.getpos()[0]} : balise inconnue <{tag}>")
        elif tag not in SEULES:
            self.ouvertes.append((tag, self.getpos()[0]))

    def handle_startendtag(self, tag, attrs):
        if tag not in CONNUES:
            self.fautes.append(f"ligne {self.getpos()[0]} : balise inconnue <{tag}/>")

    def handle_endtag(self, tag):
        if tag in SEULES or tag not in CONNUES:
            return
        if self.ouvertes and self.ouvertes[-1][0] == tag:
            self.ouvertes.pop()
        else:
            self.fautes.append(f"ligne {self.getpos()[0]} : </{tag}> ne ferme pas la dernière balise ouverte")


def auteur() -> str:
    """Nom configuré dans git : il ne doit pas être dans le manuel."""
    fait = subprocess.run(["git", "config", "user.name"], capture_output=True, text=True, encoding="utf-8")
    return fait.stdout.strip()


def structure(source: str) -> list[str]:
    """Ce qui doit être pareil dans les quatre langues, dans l'ordre."""
    sortie = []
    for m in NUMEROTE.finditer(source):
        a = dict(re.findall(r'([\w-]+)="([^"]*)"', m[2]))
        # le terme d'index est traduit ; l'identifiant, la source et la classe non
        details = " ".join(f"{k}={a[k]}" for k in ("id", "src", "class", "vue", "cle") if k in a)
        sortie.append(f"{m[1]} {details}".strip())
    return sortie


def parite(reference: str, autre: str) -> str | None:
    """Première différence de structure, ou None."""
    a, b = structure(reference), structure(autre)
    for n, (x, y) in enumerate(zip(a, b), 1):
        if x != y:
            return f"élément {n} : <{x}> en français, <{y}> ici"
    if len(a) != len(b):
        plus = (a if len(a) > len(b) else b)[min(len(a), len(b))]
        return f"{len(a)} éléments en français, {len(b)} ici ; le premier en trop : <{plus}>"
    return None


def texte_visible(source: str) -> str:
    """Sans balises ni codes ; libellés, palettes et renvois deviennent « § »."""
    source = re.sub(r"<(code|kbd)>.*?</\1>", " ", source, flags=re.S)
    attributs = " ".join(re.findall(r'(?:alt|titre|sous|t)="([^"]*)"', source))
    return re.sub(r"\{\{[^}]*\}\}|\[\[[^\]]*\]\]", "§", attributs + " \n " + re.sub(r"<[^>]+>", " \n ", source))


def francais_restant(source: str, langue: str) -> list[str]:
    """Lignes où au moins deux mots sont propres au français."""
    connus = set(FRANCAIS[langue].split())
    restes = []
    for ligne in texte_visible(source).split("\n"):
        trouves = [m for m in re.findall(r"[a-zàâçéèêëîïôûùœ]+", ligne.lower()) if m in connus]
        if len(trouves) >= 2 or re.search(r"\b[ldnsj]'[aeiouéèêh]\w+", ligne) and langue != "it":
            restes.append(re.sub(r"\s+", " ", ligne).strip()[:90])
    return restes


def ecriture(source: str, langue: str) -> list[str]:
    texte = texte_visible(source)
    fautes = []
    for motif, raison in CONFIDENTIEL:
        m = re.search(motif, re.sub(r"<[^>]+>", " ", source))
        if m:
            fautes.append(f"{raison} : {m[0]}")
    for motif, raison in ETRANGER.get(langue, []):
        m = re.search(rf".{{0,20}}(?:{motif}).{{0,20}}", texte)
        if m:
            fautes.append(f"{raison} : {m[0].strip()}")
    return fautes


def sources(manuel) -> None:
    """Tout ce qui se contrôle avant d'ouvrir le navigateur."""
    nom = auteur()
    version = re.search(r'^version\s*=\s*"([^"]+)"', manuel.cargo, re.MULTILINE)
    if not version or version[1] != manuel.version:
        manuel.manques.append(f"version : le texte décrit {manuel.version}, l'application est en {version[1] if version else '?'}")
    for (langue, ident), source in manuel.sources.items():
        ou = f"chapitres/{langue}/{ident}.html"
        manuel.fautes += [f"{ou} : {f}" for f in Balises(source).fautes + ecriture(source, langue)]
        if nom and nom.lower() in source.lower():
            manuel.fautes.append(f"{ou} : nom d'une personne")
        if langue == "fr":
            continue
        manuel.fautes += [f"{ou} : français resté : {f}" for f in francais_restant(source, langue)]
        reference = manuel.sources.get(("fr", ident))
        ecart = parite(reference, source) if reference else None
        if ecart:
            manuel.fautes.append(f"{ou} : structure différente du français, {ecart}")
    groupes = {"textes.json": {"": manuel.textes}, "schemas/textes.json": manuel.textes_schemas}
    for fichier, groupe in groupes.items():
        for nom, cles in groupe.items():
            if nom and nom != "_commun" and not (manuel.ici / "schemas" / f"{nom}.svg").exists():
                manuel.fautes.append(f"{fichier} : « {nom} » n'a pas de dessin")
            for cle, traductions in cles.items():
                ou = f"{fichier} : {nom}.{cle}" if nom else f"{fichier} : {cle}"
                if isinstance(traductions, str):  # le même dans les quatre langues
                    continue
                for langue in manuel.langues:
                    if langue not in traductions:
                        manuel.fautes.append(f"{ou} absent en {langue}")
                        continue
                    manuel.fautes += [f"{ou} ({langue}) : {f}" for f in ecriture(traductions[langue], langue)]
                    if langue != "fr":
                        manuel.fautes += [f"{ou} ({langue}) : français resté : {f}" for f in francais_restant(traductions[langue], langue)]


# ------------------------------------------------------- mesures du navigateur

# Écrit la liste des fautes dans <pre id="mesures">. Schémas : texte plus grand
# que sa boîte, hors du dessin, ou sur un autre texte. Pages : élément plus large
# que la colonne ou que sa case.
MESURE = r"""
document.fonts.ready.then(() => {
  const fautes = [], net = (e) => (e.textContent || "").trim().replace(/\s+/g, " ").slice(0, 60);
  const langue = (e) => (e.closest("[lang]") || document.documentElement).lang;
  for (const s of document.querySelectorAll("svg.s")) {
    const cadre = s.getBoundingClientRect(), lignes = [];
    for (const d of s.querySelectorAll(".t")) {
      const boite = d.parentElement.getBoundingClientRect(), p = d.firstElementChild, r = p.getBoundingClientRect();
      const nom = `schéma ${d.dataset.t} (${langue(s)})`;
      if (r.height > boite.height + 0.6) fautes.push(`${nom} : ${Math.ceil(r.height - boite.height)} px trop haut : ${net(p)}`);
      if (p.scrollWidth > p.clientWidth + 1) fautes.push(`${nom} : mot trop long : ${net(p)}`);
      if (boite.left < cadre.left - 1 || boite.right > cadre.right + 1 || boite.top < cadre.top - 1 || boite.bottom > cadre.bottom + 1) fautes.push(`${nom} : hors du dessin`);
      const plage = document.createRange();
      plage.selectNodeContents(p);
      for (const l of plage.getClientRects()) {
        lignes.push([nom, l]);
        if (l.left < boite.left - 0.5 || l.right > boite.right + 0.5) fautes.push(`${nom} : texte coupé au bord : ${net(p)}`);
      }
    }
    for (let i = 0; i < lignes.length; i++) for (let j = i + 1; j < lignes.length; j++) {
      const [na, a] = lignes[i], [nb, b] = lignes[j];
      if (na === nb) continue;
      const x = Math.min(a.right, b.right) - Math.max(a.left, b.left), y = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
      if (x > 1 && y > 3) fautes.push(`${na} : texte sur ${nb}`);
    }
  }
  for (const flux of document.querySelectorAll(".flux")) {
    const droite = flux.getBoundingClientRect().right;
    for (const e of flux.querySelectorAll("p, li, td, th, h3, h4, h5, figure, table, code, kbd, .note, .cadre, .deux > *")) {
      if (e.closest("svg") || e.matches(".capture")) continue; // un repère peut dépasser du bord d'une capture
      const r = e.getBoundingClientRect();
      if (r.right > droite + 1 || e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).display !== "inline") fautes.push(`${flux.style.page || "planche"} : <${e.tagName.toLowerCase()}> trop large : ${net(e)}`);
    }
  }
  const pre = document.createElement("pre");
  pre.id = "mesures";
  pre.textContent = JSON.stringify([...new Set(fautes)]);
  document.body.replaceChildren(pre);
});
"""

# --------------------------------------------------------------------- PDF


def _objets(pdf: bytes) -> dict[int, bytes]:
    """Objets du PDF, à leur place dans la table xref (écrite en clair par le
    navigateur) : chercher « obj » dans le fichier tomberait dans les images."""
    table = int(re.search(rb"startxref\s+(\d+)\s+%%EOF\s*$", pdf)[1])
    entete = re.match(rb"xref\s+0 (\d+)\s*?\n", pdf[table : table + 40])
    lignes = (pdf[table + entete.end() + 20 * n :][:20] for n in range(int(entete[1])))
    debuts = {n: int(ligne[:10]) for n, ligne in enumerate(lignes) if ligne[17:18] == b"n"}
    fins = dict(pairwise([*sorted(debuts.values()), table]))
    return {n: pdf[debut : fins[debut]] for n, debut in debuts.items()}


def _ordre(pdf: bytes, objets: dict[int, bytes]) -> list[int]:
    ordre: list[int] = []

    def parcourir(n: int) -> None:
        corps = objets[n]
        if b"/Kids" in corps:
            for enfant in re.findall(rb"(\d+) 0 R", re.search(rb"/Kids \[(.*?)\]", corps, re.S)[1]):
                parcourir(int(enfant))
        else:
            ordre.append(n)

    parcourir(int(re.search(rb"/Type /Catalog\s*/Pages (\d+) 0 R", pdf)[1]))
    return ordre


def pages_du_pdf(pdf: bytes) -> tuple[dict[str, int], int]:
    """Page de chaque ancre, lue dans le dictionnaire /Dests écrit par le
    navigateur (objets en clair : Edge et Chrome écrivent du PDF 1.4)."""
    objets = _objets(pdf)
    ordre = _ordre(pdf, objets)
    dests = objets[int(re.search(rb"/Dests (\d+) 0 R", pdf)[1])]
    rang = {n: i for i, n in enumerate(ordre, 1)}
    return {nom.decode("ascii"): rang[int(n)] for nom, n in re.findall(rb"/([\w.\-]+) \[(\d+) 0 R /XYZ", dests)}, len(ordre)


def bas_du_contenu(flux: bytes, hauteur: float = 841.92) -> float:
    """Part de la hauteur utile occupée, de 0 à 1 : le trait ou le texte le plus
    bas entre l'en-tête et le pied (23 mm et 19 mm de marge, voir style.css)."""
    haut, bas = hauteur - 23 / 25.4 * 72, 18.5 / 25.4 * 72
    ctm, pile, nombres, chemin, plus_bas = (1.0, 0.0, 0.0, 1.0, 0.0, 0.0), [], [], [], haut
    flux = re.sub(rb"\((?:\\.|[^\\)])*\)|<[0-9A-Fa-f\s]*>", b" ", flux)

    def mult(m, n):
        a, b, c, d, e, f = m
        g, h, i, j, k, l = n
        return (a * g + b * i, a * h + b * j, c * g + d * i, c * h + d * j, e * g + f * i + k, e * h + f * j + l)

    for mot in flux.split():
        try:
            nombres.append(float(mot))
            continue
        except ValueError:
            pass
        op, points = mot.decode("latin-1"), []
        if op == "q":
            pile.append(ctm)
        elif op == "Q":
            ctm = pile.pop() if pile else ctm
        elif op == "cm" and len(nombres) >= 6:
            ctm = mult(tuple(nombres[-6:]), ctm)
        elif op == "Tm" and len(nombres) >= 6:
            points = [tuple(nombres[-2:])]
        elif op in ("m", "l") and len(nombres) >= 2:
            chemin.append(tuple(nombres[-2:]))
        elif op == "c" and len(nombres) >= 6:
            chemin.append(tuple(nombres[-2:]))
        elif op == "re" and len(nombres) >= 4:
            x, y, l, h = nombres[-4:]
            chemin += [(x, y), (x + l, y + h)]
        elif op in ("f", "f*", "S", "s", "B", "B*", "b"):
            points, chemin = chemin, []
        elif op == "n":
            chemin = []
        elif op == "Do":
            points = [(0, 0), (1, 1)]
        nombres = []
        for x, y in points:
            v = x * ctm[1] + y * ctm[3] + ctm[5]
            if bas <= v <= haut:
                plus_bas = min(plus_bas, v)
    return (haut - plus_bas) / (haut - bas)


def remplissage(pdf: bytes) -> list[float]:
    """Pour chaque page, la part de la hauteur utile occupée."""
    objets = _objets(pdf)
    sortie = []
    for n in _ordre(pdf, objets):
        contenu = objets[int(re.search(rb"/Contents (\d+) 0 R", objets[n])[1])]
        flux = re.search(rb"/Length (\d+)[^R]*?stream\r?\n", contenu)
        sortie.append(bas_du_contenu(zlib.decompress(contenu[flux.end() : flux.end() + int(flux[1])])))
    return sortie


def pages_creuses(pdf: bytes, seuil: float = 0.3) -> list[int]:
    """Pages remplies à moins de 30 % de leur hauteur."""
    return [n for n, part in enumerate(remplissage(pdf), 1) if part < seuil]


def signets(page: str, pdf: bytes) -> list[str]:
    """Signets du PDF différents des titres de la page HTML. Un titre collé au
    haut d'une page y entre deux fois (« Un titreUn titre ») : le navigateur le
    dessine aussi pour la page d'avant, hors cadre ; 1 mm au-dessus l'évite."""

    def nu(t: str) -> str:
        return re.sub(r"\s", "", t)

    def titre(brut: bytes) -> str:
        if brut.startswith(b"<"):
            return bytes.fromhex(brut[1:-1].decode("ascii")).decode("utf-16")
        return re.sub(rb"\\(.)", rb"\1", brut[1:-1]).decode("latin-1")

    attendus = [html.unescape(re.sub(r"<[^>]+>", "", t)) for _, t in re.findall(r"<h([1-6])\b[^>]*>(.*?)</h\1>", page, re.S)]
    lus = [titre(m[1]) for _, corps in sorted(_objets(pdf).items()) if (m := re.search(rb"/Title (<[0-9A-F]+>|\((?:\\.|[^\\)])*\))\s*/Dest", corps))]
    if len(attendus) != len(lus):
        return [f"signets : {len(lus)} dans le PDF, {len(attendus)} titres"]
    return [f"signet « {lu} » au lieu de « {attendu} »" for lu, attendu in zip(lus, attendus, strict=True) if nu(lu) != nu(attendu)]
