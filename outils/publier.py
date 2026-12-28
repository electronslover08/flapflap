#!/usr/bin/env python3
"""Prépare, contrôle et publie une version de FlapFlap.

    py outils/publier.py --notes notes.md              construit et contrôle
    py outils/publier.py --notes notes.md --publier    puis publie sur GitHub

À lancer depuis une console où Rust compile (« x64 Native Tools » de Visual
Studio, si cargo ne trouve pas link.exe), sur un dépôt sans modification.

Les tests de l'interface et du cœur passent d'abord : un échec arrête tout.

1. Installateur signé : `npm run tauri build` avec la clé privée des mises à
   jour (par défaut %USERPROFILE%\\.tauri\\flapflap.key, ou --cle). Cette clé
   n'est jamais dans le dépôt. PERDUE, elle ne se remplace pas : les FlapFlap
   déjà installés n'accepteront plus aucune mise à jour.
2. `latest.json` : ce que lit chaque FlapFlap installé. « notes » est le texte
   de --notes, affiché sous « Nouveautés » : des phrases simples, des
   paragraphes séparés par une ligne vide, pas de Markdown.
3. Page GitHub : la section de cette version dans CHANGELOG.md, mise en forme,
   avec les images prises à l'étiquette publiée (publication/notes-github.md).
4. Contrôle avec la clé publique livrée dans tauri.conf.json (test Rust
   `paquet_publie`, le même code que l'application).
5. --publier : brouillon avec tous les fichiers, puis publication d'un coup :
   « latest » ne désigne jamais une version sans son annonce.
"""
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
from datetime import datetime, timezone

RACINE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
APP = os.path.join(RACINE, "app")
DEPOT = "electronslover08/flapflap"
SORTIE = os.path.join(RACINE, "publication")


def lancer(commande, **options):
    """Commande arrêtée à la première erreur, sortie laissée visible."""
    print(">", " ".join(commande), flush=True)
    return subprocess.run(commande, check=True, **options)


def lire_sortie(commande):
    return subprocess.run(commande, check=True, capture_output=True, text=True, encoding="utf-8", cwd=RACINE).stdout.strip()


def version():
    with open(os.path.join(APP, "Cargo.toml"), encoding="utf-8") as f:
        return re.search(r'^version = "([^"]+)"', f.read(), re.M).group(1)


def notes_github(v):
    """Section de la version `v` dans CHANGELOG.md, avec des liens complets."""
    with open(os.path.join(RACINE, "CHANGELOG.md"), encoding="utf-8") as f:
        trouve = re.search(rf"^## \[{re.escape(v)}\] — (.+?)\n(.*?)(?=^## \[|\Z)", f.read(), re.M | re.S)
    if not trouve:
        sys.exit(f"CHANGELOG.md : pas de section [{v}].")
    if not re.match(r"\d{2}\.\d{2}\.\d{4}\b", trouve.group(1)):
        sys.exit(f"CHANGELOG.md : la section [{v}] n'a pas de date (« {trouve.group(1)} »).")
    texte = trouve.group(2).strip() + "\n"
    for image in re.findall(r'(?:src|srcset)="([^":]+)"', texte):
        if not lire_sortie(["git", "ls-files", "--", image]):
            sys.exit(f"CHANGELOG.md : image absente du dépôt : {image}")
    return re.sub(r'((?:src|srcset)=")([^":]+")', rf"\1https://raw.githubusercontent.com/{DEPOT}/v{v}/\2", texte)


def main():
    p = argparse.ArgumentParser(description="Prépare et publie une version de FlapFlap.")
    p.add_argument("--notes", required=True, help="nouveautés montrées dans l'application, en texte simple")
    p.add_argument("--cle", default=os.path.join(os.path.expanduser("~"), ".tauri", "flapflap.key"))
    p.add_argument("--publier", action="store_true", help="publier sur GitHub après les contrôles")
    a = p.parse_args()
    v = version()
    nom = f"FLAPFLAP_{v}_x64-setup.exe"
    with open(a.notes, encoding="utf-8") as f:
        notes = f.read().strip()
    if re.search(r"^\s*([#*+~?-]|\d+\.)\s|\]\(|\*\*|`", notes, re.M):
        sys.exit("Notes : texte simple seulement (ni liste, ni titre, ni lien, ni gras).")
    page = notes_github(v)
    if not os.path.isfile(a.cle):
        sys.exit(f"Clé privée introuvable : {a.cle}")
    if lire_sortie(["git", "status", "--porcelain"]):
        sys.exit("Le dépôt contient des modifications non enregistrées.")
    if lire_sortie(["git", "tag", "--list", f"v{v}"]):
        sys.exit(f"La version {v} est déjà publiée : changer app/Cargo.toml et app/package.json.")

    with open(a.cle, encoding="ascii") as f:
        env = {**os.environ, "TAURI_SIGNING_PRIVATE_KEY": f.read().strip(), "TAURI_SIGNING_PRIVATE_KEY_PASSWORD": ""}
    npm = shutil.which("npm") or "npm"
    lancer([npm, "test"], cwd=APP)
    lancer(["cargo", "test", "--workspace"], cwd=APP)
    lancer([npm, "run", "tauri", "build", "--", "--config", '{"bundle":{"createUpdaterArtifacts":true}}'], cwd=APP, env=env)
    cible = os.path.join(os.environ.get("CARGO_TARGET_DIR", os.path.join(APP, "target")), "release", "bundle", "nsis")
    os.makedirs(SORTIE, exist_ok=True)
    installateur = os.path.join(SORTIE, nom)
    shutil.copyfile(os.path.join(cible, nom), installateur)
    with open(os.path.join(cible, nom + ".sig"), encoding="ascii") as f:
        signature = f.read().strip()
    page_github = os.path.join(SORTIE, "notes-github.md")
    with open(page_github, "w", encoding="utf-8", newline="\n") as f:
        f.write(page)
    annonce = os.path.join(SORTIE, "latest.json")
    with open(annonce, "w", encoding="utf-8", newline="\n") as f:
        json.dump(
            {
                "version": v,
                "notes": notes,
                "pub_date": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
                "platforms": {"windows-x86_64": {"signature": signature, "url": f"https://github.com/{DEPOT}/releases/download/v{v}/{nom}"}},
            },
            f,
            ensure_ascii=False,
            indent=2,
        )
    lancer(["cargo", "test", "-p", "flapflap-app", "paquet_publie", "--", "--ignored", "--nocapture"], cwd=APP, env={**os.environ, "FLAPFLAP_PUBLICATION": SORTIE})
    print(f"Prêt : {installateur} ({os.path.getsize(installateur)} octets) et {annonce}")
    if not a.publier:
        return
    if lire_sortie(["git", "rev-parse", "HEAD"]) != lire_sortie(["git", "rev-parse", "origin/main"]):
        sys.exit("Le commit construit n'est pas celui de origin/main : pousser d'abord.")
    lancer(["gh", "release", "create", f"v{v}", installateur, annonce, os.path.join(RACINE, "MODE_EMPLOI.pdf"),
            "-R", DEPOT, "--draft", "--target", "main", "--title", f"FlapFlap {v}", "--notes-file", page_github])
    lancer(["gh", "release", "edit", f"v{v}", "-R", DEPOT, "--draft=false", "--latest"])
    print("Publié. Récupérer l'étiquette : git fetch --tags")


if __name__ == "__main__":
    main()
