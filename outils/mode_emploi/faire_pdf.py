"""Fabrique MODE_EMPLOI.pdf (racine du dépôt) depuis mode_emploi.html.

    py outils/mode_emploi/faire_pdf.py

- Les numéros des palettes (annexe B) viennent de app/tables/flapflap.json, seule
  source des tables : rien n'est recopié à la main dans la page.
- Les espaces insécables du français sont ajoutées ici.
- Impression par Edge ou Chrome, sans fenêtre et avec un profil temporaire. Les
  captures .png de ce dossier viennent de outils/captures.ps1 (matériel simulé).
"""

import html
import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ICI = Path(__file__).resolve().parent
RACINE = ICI.parent.parent
SORTIE = RACINE / "MODE_EMPLOI.pdf"
NAVIGATEURS = [
    Path(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
    Path(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
]
INSECABLE = "\u00a0"


def palettes() -> str:
    """Annexe B : numéro et texte de chaque palette imprimée, par module."""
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


def typographie(page: str) -> str:
    """Espaces insécables avant : ; ? ! » et après «, hors balises et styles."""
    entete, corps = page.split("<body>", 1)
    morceaux = re.split(r"(<[^>]+>)", corps)
    for i in range(0, len(morceaux), 2):
        texte = re.sub(r" ([:;?!»])", INSECABLE + r"\1", morceaux[i])
        morceaux[i] = texte.replace("« ", "«" + INSECABLE)
    return entete + "<body>" + "".join(morceaux)


def verifier_version(page: str) -> None:
    """Le mode d'emploi décrit une version précise : la signaler si elle a changé."""
    cargo = (RACINE / "app/Cargo.toml").read_text(encoding="utf-8")
    trouvee = re.search(r'^version\s*=\s*"([^"]+)"', cargo, re.MULTILINE)
    decrite = re.search(r'data-version="([^"]+)"', page)
    if not trouvee or not decrite:
        raise SystemExit("Version introuvable dans app/Cargo.toml ou dans mode_emploi.html.")
    if trouvee[1] != decrite[1]:
        print(f"Attention : le texte décrit FlapFlap {decrite[1]}, l'application est en {trouvee[1]}.")


def main() -> int:
    navigateur = next((n for n in NAVIGATEURS if n.exists()), None)
    if navigateur is None:
        print("Ni Edge ni Chrome : PDF non fabriqué.")
        return 1
    page = (ICI / "mode_emploi.html").read_text(encoding="utf-8")
    verifier_version(page)
    if page.count("<!--PALETTES-->") != 1:
        raise SystemExit("Repère <!--PALETTES--> attendu une fois dans mode_emploi.html.")
    page = typographie(page.replace("<!--PALETTES-->", palettes()))
    # à côté des captures : les liens relatifs et le sommaire restent valables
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
                    f"--print-to-pdf={neuf}",
                    complete.as_uri(),
                ],
                check=True,
                capture_output=True,
                timeout=90,
            )
            if not neuf.exists():
                print("Le navigateur n'a pas écrit le PDF.")
                return 1
            SORTIE.write_bytes(neuf.read_bytes())
    finally:
        complete.unlink()
    print(f"{SORTIE} ({SORTIE.stat().st_size} octets)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
