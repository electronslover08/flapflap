"""Fabrique MODE_EMPLOI.pdf (racine du dépôt) depuis chapitres/*.html.

    py outils/mode_emploi/faire_pdf.py

Un fichier par partie, dans l'ordre des noms ; style.css pour l'apparence. Le
HTML est ordinaire, avec quatre raccourcis :

    <partie titre="…">                     titre de partie (sommaire, signets)
    <chapitre id="…" titre="…" sous="…">   nouvelle page, numéro automatique
    <vue src="…" x= y= w= h= …>…</vue>     capture recadrée (voir vue())
    [[id]]  [[id|page]]                    renvoi : « chapitre 5, page 23 » ou « page 23 »

Rien n'est recopié à la main : numéros de chapitres, sommaire, pages des renvois,
version (VERSION, comparée à app/Cargo.toml) et numéros des palettes
(app/tables/flapflap.json). Les pages sont lues dans le PDF que vient d'écrire
le navigateur, puis le PDF est refait jusqu'à ce qu'elles ne bougent plus.
Impression par Edge ou Chrome, sans fenêtre et avec un profil temporaire.
"""

import html
import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

VERSION = "0.7.0"  # version que le texte décrit
DATE = "décembre 2026"
ICI = Path(__file__).resolve().parent
RACINE = ICI.parent.parent
SORTIE = RACINE / "MODE_EMPLOI.pdf"
NAVIGATEURS = [
    Path(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
    Path(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
]
INSECABLE = "\u00a0"


def attributs(texte: str) -> dict[str, str]:
    return dict(re.findall(r'(\w+)="([^"]*)"', texte))


def sans_balises(texte: str) -> str:
    return html.unescape(re.sub(r"<[^>]+>", "", texte)).strip()


def palettes() -> str:
    """Numéro et texte de chaque palette imprimée, par module."""
    tables = json.loads((RACINE / "app/tables/flapflap.json").read_text(encoding="utf-8"))
    blocs = []
    for rang, champ in enumerate(tables["champs"]):
        if champ["cle"] in ("heure", "minute"):
            continue  # décrits par une phrase dans la page
        lignes = "".join(
            f"<li><b>{html.escape(numero)}</b><span>{html.escape(texte)}</span></li>"
            for numero, texte in champ["textes"].items()
        )
        titre = f"{html.escape(champ['libelle'])} <small>adresse {rang}, {champ['positions']} positions</small>"
        blocs.append(f'<section class="rouleau"><h3>{titre}</h3><ol>{lignes}</ol></section>')
    return "".join(blocs)


def vue(m: re.Match) -> str:
    """Capture 1100 x 700 recadrée en (x, y, w, h), avec repères et légende.

    larg : largeur sur la page, en % ; rep : « a,b;a,b » en pixels de la capture,
    numérotés dans l'ordre ; alt : description pour les lecteurs d'écran."""
    a = attributs(m[1])
    if not (ICI / "images" / f"{a['src']}.png").exists():
        raise SystemExit(f"Image absente : images/{a['src']}.png")
    reperes = "".join(
        '<i style="--a:{};--b:{}">{}</i>'.format(*point.split(","), n)
        for n, point in enumerate(a.get("rep", "").split(";"), 1)
        if point
    )
    legende = f"<figcaption>{m[2].strip()}</figcaption>" if m[2].strip() else ""
    return (
        f'<figure style="width:{a.get("larg", "100")}%"><div class="vue" role="img" aria-label="{a["alt"]}" '
        f'style="--x:{a.get("x", 0)};--y:{a.get("y", 31)};--w:{a.get("w", 1100)};--h:{a.get("h", 669)};'
        f'background-image:url(images/{a["src"]}.png)">{reperes}</div>{legende}</figure>'
    )


def assembler() -> tuple[str, list[dict]]:
    """Corps de la page, et plan : parties, chapitres et sections (h2)."""
    corps = "\n".join(f.read_text(encoding="utf-8") for f in sorted((ICI / "chapitres").glob("*.html")))
    corps = re.sub(r"<!--(?!PALETTES|SOMMAIRE).*?-->", "", corps, flags=re.S)
    corps = re.sub(r"<vue ([^>]*)>(.*?)</vue>", vue, corps, flags=re.S)
    plan: list[dict] = []
    etat = {"partie": "", "chapitre": 0, "annexe": 0, "section": 0, "id": ""}

    def repere(m: re.Match) -> str:
        if m["partie"] is not None:
            etat["partie"] = attributs(m["partie"])["titre"]
            plan.append({"niveau": 0, "titre": etat["partie"]})
            return ""
        if m["chapitre"] is not None:
            a = attributs(m["chapitre"])
            genre = "annexe" if "annexe" in a else "chapitre"
            etat[genre] += 1
            numero = chr(64 + etat["annexe"]) if genre == "annexe" else str(etat["chapitre"])
            etat["id"], etat["section"] = a["id"], 0
            plan.append({"niveau": 1, "id": a["id"], "titre": a["titre"], "numero": numero})
            return (
                f'<header class="chapitre" id="{a["id"]}"><span class="num">{numero}</span><div>'
                f'<small>{etat["partie"]}</small><h1>{a["titre"]}</h1><p>{a["sous"]}</p></div></header>'
            )
        etat["section"] += 1
        ident = attributs(m["h2"]).get("id", f'{etat["id"]}.{etat["section"]}')
        plan.append({"niveau": 2, "id": ident, "titre": sans_balises(m["titre"])})
        return f'<h2 id="{ident}">{m["titre"]}</h2>'

    motif = r"<partie (?P<partie>[^>]*)>|<chapitre (?P<chapitre>[^>]*)>|<h2(?P<h2>[^>]*)>(?P<titre>.*?)</h2>"
    return re.sub(motif, repere, corps, flags=re.S), plan


def sommaire(plan: list[dict], pages: dict[str, int]) -> str:
    sortie, ouvert = [], False
    for p in plan:
        if p["niveau"] == 0:
            sortie.append(("</div>" if ouvert else "") + f'<div class="som-partie"><h2 class="som-titre">{p["titre"]}</h2>')
            ouvert = True
        elif p["niveau"] == 1:
            sortie.append(f'<a class="som-chapitre" href="#{p["id"]}"><span class="num petit">{p["numero"]}</span><b>{p["titre"]}</b><em>{pages.get(p["id"], 0)}</em></a>')
        else:
            sortie.append(f'<a class="som-section" href="#{p["id"]}"><span>{p["titre"]}</span><em>{pages.get(p["id"], 0)}</em></a>')
    return "".join(sortie) + ("</div>" if ouvert else "")


def renvois(page: str, plan: list[dict], pages: dict[str, int]) -> str:
    connus = {p["id"]: p for p in plan if "id" in p}

    def lien(m: re.Match) -> str:
        ident, _, forme = m[1].partition("|")
        if ident not in connus:
            raise SystemExit(f"Renvoi inconnu : [[{m[1]}]]")
        n = pages.get(ident, 0)
        numero = connus[ident].get("numero")
        texte = f"page {n}" if forme == "page" or not numero else (f"annexe {numero}, page {n}" if numero.isalpha() else f"chapitre {numero}, page {n}")
        return f'<a class="renvoi" href="#{ident}">{texte.replace(" ", INSECABLE)}</a>'

    return re.sub(r"\[\[([^\]]+)\]\]", lien, page)


def typographie(page: str) -> str:
    """Espaces insécables avant : ; ? ! » et après «, hors balises et styles."""
    entete, corps = page.split("<body>", 1)
    morceaux = re.split(r"(<[^>]+>)", corps)
    for i in range(0, len(morceaux), 2):
        texte = re.sub(r" ([:;?!»])", INSECABLE + r"\1", morceaux[i])
        morceaux[i] = texte.replace("« ", "«" + INSECABLE)
    return entete + "<body>" + "".join(morceaux)


def pages_du_pdf(pdf: bytes) -> tuple[dict[str, int], int]:
    """Page de chaque ancre, lue dans le dictionnaire /Dests écrit par le
    navigateur (objets en clair : Edge et Chrome écrivent du PDF 1.4)."""
    objets = {int(n): corps for n, corps in re.findall(rb"(?:^|\n)(\d+) 0 obj\s(.*?)\sendobj", pdf, re.S)}
    ordre: list[int] = []

    def parcourir(n: int) -> None:
        corps = objets[n]
        if b"/Kids" in corps:
            for enfant in re.findall(rb"(\d+) 0 R", re.search(rb"/Kids \[(.*?)\]", corps, re.S)[1]):
                parcourir(int(enfant))
        else:
            ordre.append(n)

    parcourir(int(re.search(rb"/Type /Catalog\s*/Pages (\d+) 0 R", pdf)[1]))
    dests = objets[int(re.search(rb"/Dests (\d+) 0 R", pdf)[1])]
    rang = {n: i for i, n in enumerate(ordre, 1)}
    return {nom.decode("ascii"): rang[int(n)] for nom, n in re.findall(rb"/([\w.\-]+) \[(\d+) 0 R /XYZ", dests)}, len(ordre)


def imprimer(navigateur: Path, page: str) -> bytes:
    # à côté des images : les liens relatifs restent valables
    complete = ICI / "mode_emploi.complet.html"
    complete.write_text(page, encoding="utf-8")
    try:
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as profil:
            neuf = Path(profil) / "mode_emploi.pdf"
            subprocess.run(
                [
                    str(navigateur),
                    "--headless=new",
                    "--disable-gpu",
                    "--no-first-run",
                    f"--user-data-dir={profil}",
                    "--no-pdf-header-footer",
                    "--generate-pdf-document-outline",
                    f"--print-to-pdf={neuf}",
                    complete.as_uri(),
                ],
                check=True,
                capture_output=True,
                timeout=120,
            )
            if not neuf.exists():
                raise SystemExit("Le navigateur n'a pas écrit le PDF.")
            return neuf.read_bytes()
    finally:
        complete.unlink()


def verifier_version() -> None:
    cargo = (RACINE / "app/Cargo.toml").read_text(encoding="utf-8")
    trouvee = re.search(r'^version\s*=\s*"([^"]+)"', cargo, re.MULTILINE)
    if not trouvee:
        raise SystemExit("Version introuvable dans app/Cargo.toml.")
    if trouvee[1] != VERSION:
        print(f"Attention : le texte décrit FlapFlap {VERSION}, l'application est en {trouvee[1]}.")


def main() -> int:
    navigateur = next((n for n in NAVIGATEURS if n.exists()), None)
    if navigateur is None:
        print("Ni Edge ni Chrome : PDF non fabriqué.")
        return 1
    verifier_version()
    style = (ICI / "style.css").read_text(encoding="utf-8")
    corps, plan = assembler()
    if corps.count("<!--PALETTES-->") != 1 or corps.count("<!--SOMMAIRE-->") != 1:
        raise SystemExit("Repères <!--PALETTES--> et <!--SOMMAIRE--> attendus une fois chacun.")
    corps = corps.replace("<!--PALETTES-->", palettes())
    pages: dict[str, int] = {}
    for essai in range(1, 6):
        page = corps.replace("<!--SOMMAIRE-->", sommaire(plan, pages))
        page = renvois(page, plan, pages)
        page = (
            f'<!doctype html><html lang="fr"><head><meta charset="utf-8"><title>FlapFlap : mode d\'emploi</title>'
            f"<style>{style}</style></head><body>{page}</body></html>"
        )
        page = page.replace("{{VERSION}}", VERSION).replace("{{DATE}}", DATE)
        pdf = imprimer(navigateur, typographie(page))
        trouvees, total = pages_du_pdf(pdf)
        manquantes = [p["id"] for p in plan if "id" in p and p["id"] not in trouvees]
        if manquantes:
            raise SystemExit(f"Ancres absentes du PDF : {manquantes}")
        if trouvees == pages:
            SORTIE.write_bytes(pdf)
            print(f"{SORTIE} : {total} pages, {len(pdf)} octets, pages stables au passage {essai}")
            return 0
        pages = trouvees
    raise SystemExit("Les numéros de page ne se stabilisent pas.")


if __name__ == "__main__":
    sys.exit(main())
