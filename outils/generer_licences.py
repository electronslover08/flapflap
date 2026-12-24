#!/usr/bin/env python3
"""Licences tierces de l'application (lot 6) -> app/licences/*.txt.

    py outils/generer_licences.py

- rust.txt : cargo-about 0.9.3 (`cargo install cargo-about --version 0.9.3
  --locked --features cli`), hors ligne (--frozen ; faire `cargo fetch
  --locked` dans app/ si des sources manquent), configuration app/about.toml
  (crates privés ignorés, Windows x64, sans dépendances de build ni de test),
  gabarit app/licences/rust.hbs.
- javascript.txt : paquets de `dependencies` de app/package.json et leurs
  dépendances (le paquet Vite ne contient rien d'autre : vérifié par
  licences.test.ts), avec leurs fichiers LICENSE.
- autres.txt : icônes Fluent UI (app/src/icones/LICENCE.txt) et palette
  Dracula (MIT, texte du dépôt dracula/dracula-theme lu le 17.11.2026).
- empreintes.json : SHA-256 de Cargo.lock, package-lock.json et about.toml ;
  licences.test.ts les recalcule : si une dépendance change, relancer ce
  script.

Contrôle : aucun chemin de ce PC (dossier d'utilisateur, D:\\005…) dans les
fichiers produits.
"""
import hashlib
import json
import os
import re
import subprocess
import sys

RACINE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
APP = os.path.join(RACINE, "app")
SORTIE = os.path.join(APP, "licences")

DRACULA = """Jeu de couleurs « Dracula » : palette et nom du projet Dracula Theme
(https://draculatheme.com, https://github.com/dracula/dracula-theme).

The MIT License (MIT)

Copyright (c) 2023 Dracula Theme

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
"""


def ecrire(nom: str, texte: str) -> None:
    texte = texte.replace("\r\n", "\n")
    interdits = [os.path.expanduser("~"), RACINE, RACINE.replace("\\", "/")]
    for x in interdits:
        if x and x.lower() in texte.lower():
            sys.exit(f"{nom} : chemin de ce PC trouvé ({x}), fichier non écrit")
    with open(os.path.join(SORTIE, nom), "w", encoding="utf-8", newline="\n") as f:
        f.write(texte)
    print(f"{nom} : {len(texte.encode('utf-8'))} octets")


def cargo_about(*options: str) -> str:
    temporaire = os.path.join(SORTIE, "rust.tmp")
    r = subprocess.run(
        ["cargo", "about", "generate", "--frozen", "--workspace", "-c", "about.toml", *options, "-o", temporaire],
        cwd=APP, capture_output=True, text=True, encoding="utf-8", errors="replace",
    )
    if r.returncode != 0:
        sys.exit("cargo about a échoué :\n" + r.stderr[-3000:])
    with open(temporaire, encoding="utf-8") as f:
        texte = f.read()
    os.remove(temporaire)
    return texte


def sources_mpl() -> str:
    """MPL-2.0, section 3.2 : qui distribue la forme exécutable doit dire où
    obtenir le code source. Composants utilisés sans modification : page
    crates.io de la version exacte et dépôt déclaré par le composant."""
    donnees = json.loads(cargo_about("--format", "json"))
    lignes = []
    for licence in donnees["licenses"]:
        if licence["id"] != "MPL-2.0":
            continue
        for u in licence["used_by"]:
            c = u["crate"]
            lignes.append(f"  - {c['name']} {c['version']} : https://crates.io/crates/{c['name']}/{c['version']}"
                          + (f" (dépôt : {c['repository']})" if c.get("repository") else ""))
    if not lignes:
        return ""
    return "\n".join([
        "", "=" * 72,
        "Code source des composants sous Mozilla Public License 2.0",
        "-" * 72,
        "Ces composants sont utilisés sans modification. Leur code source (MPL-2.0,",
        "section 3.2) s'obtient à ces adresses :",
        *sorted(lignes), "",
    ])


def rust() -> None:
    ecrire("rust.txt", cargo_about(os.path.join("licences", "rust.hbs")) + sources_mpl())


def javascript() -> None:
    with open(os.path.join(APP, "package.json"), encoding="utf-8") as f:
        racine = json.load(f)
    vus: dict = {}
    a_voir = list(racine.get("dependencies", {}))
    while a_voir:
        nom = a_voir.pop(0)
        if nom in vus:
            continue
        dossier = os.path.join(APP, "node_modules", *nom.split("/"))
        with open(os.path.join(dossier, "package.json"), encoding="utf-8") as f:
            p = json.load(f)
        fichiers = sorted(x for x in os.listdir(dossier) if re.match(r"(?i)^(licen[cs]e|copying)", x) and not x.lower().endswith(".spdx"))
        textes = []
        for x in fichiers:
            with open(os.path.join(dossier, x), encoding="utf-8", errors="replace") as f:
                textes.append(f"--- {x}\n{f.read().strip()}\n")
        vus[nom] = (p.get("version", "?"), p.get("license", "?"), textes)
        a_voir += list(p.get("dependencies", {}))
    lignes = ["Composants JavaScript de FLAPFLAP et textes de leurs licences",
              "Généré par outils/generer_licences.py ; ne pas modifier à la main.", ""]
    for nom, (version, licence, _) in sorted(vus.items()):
        lignes.append(f"- {nom} {version} : {licence}")
    for nom, (version, licence, textes) in sorted(vus.items()):
        lignes += ["", "=" * 72, f"{nom} {version} ({licence})", "-" * 72, *textes]
    ecrire("javascript.txt", "\n".join(lignes) + "\n")


def autres() -> None:
    with open(os.path.join(APP, "src", "icones", "LICENCE.txt"), encoding="utf-8") as f:
        icones = f.read().strip()
    texte = "\n".join([
        "Autres éléments de tiers contenus dans FLAPFLAP",
        "Généré par outils/generer_licences.py ; ne pas modifier à la main.",
        "", "=" * 72, icones, "", "=" * 72, DRACULA,
    ])
    ecrire("autres.txt", texte)


def empreintes() -> None:
    sortie = {}
    for nom in ("Cargo.lock", "package-lock.json", "about.toml"):
        with open(os.path.join(APP, nom), "rb") as f:
            sortie[nom] = hashlib.sha256(f.read()).hexdigest()
    with open(os.path.join(SORTIE, "empreintes.json"), "w", encoding="utf-8", newline="\n") as f:
        json.dump(sortie, f, indent=2)
        f.write("\n")
    print("empreintes.json : " + ", ".join(sortie))


if __name__ == "__main__":
    os.makedirs(SORTIE, exist_ok=True)
    rust()
    javascript()
    autres()
    empreintes()
