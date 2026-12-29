# FlapFlap : piloter un tableau à palettes CFF depuis un PC

FlapFlap commande un ancien tableau de quai à palettes (« Fallblatt ») des
CFF, avec son contrôleur d'origine **COTAP-I**. Il compose un départ, l'envoie,
relit ce que le tableau affiche, suit les trains de ta gare d'après l'horaire
officiel, et permet de régler les modules un par un : adresse, type, calibration.

Nous l'avons écrit pour remettre en marche le tableau de la voie 3 de Sierre.
Il est publié pour aider les personnes qui ont récupéré un tableau semblable.

> **Deutsch** – FlapFlap steuert einen alten SBB-Fallblattanzeiger mit
> COTAP-I-Steuerung von einem Windows-PC aus. Die Oberfläche und die
> [Bedienungsanleitung](MODE_EMPLOI.pdf) gibt es auf Deutsch.
>
> **Italiano** – FlapFlap comanda da un PC Windows un vecchio tabellone a palette
> delle FFS con controllore COTAP-I. L'interfaccia e il
> [manuale d'uso](MODE_EMPLOI.pdf) sono disponibili in italiano.
>
> **English** – FlapFlap drives an old Swiss railway split-flap board with a
> COTAP-I controller from a Windows PC. The interface and the
> [user manual](MODE_EMPLOI.pdf) are available in English.

![Vue Affichage](app/captures/affichage-light-1100x700.png)

## Avant de commencer : 230 V

Le tableau est raccordé au secteur, et un gros condensateur garde de l'énergie
après la coupure. Avant de toucher au câblage : fiche retirée, ou disjoncteur
coupé et bloqué. Il peut y avoir plusieurs arrivées de courant. Le chapitre 4 du
[mode d'emploi](MODE_EMPLOI.pdf) donne les trois points à contrôler. En cas de
doute, demande à une personne qualifiée.

## Est-ce que ça marchera avec mon tableau ?

**Un seul tableau a été essayé pour de vrai : celui de Sierre, voie 3** (P5v(3) à une
face, contrôleur COTAP-I, huit modules). Si le tien a physiquement la même
configuration, tout s'applique ; le chapitre 3 du mode d'emploi permet de comparer
point par point. Pour les autres, FlapFlap connaît la disposition d'après des
documents, sans aucun essai sur le vrai matériel.

| Ton tableau | Ce que tu peux attendre |
|---|---|
| Sierre, P5v(3), contrôleur COTAP-I | C'est celui pour lequel FlapFlap est fait et essayé. |
| Une des [113 gares de la liste](GARES_ET_PANNEAUX.md), avec un COTAP-I | Choisis la gare et la voie. Les palettes se commandent par leur numéro, ou par leur texte si tu importes un fichier qui le donne. FlapFlap n'écrit rien dans la mémoire des modules. **Pas essayé.** |
| Modules à palettes sans leur contrôleur | Voir `fia_modules.py` (bus RS485) et le projet [adfinis/sbb-fallblatt](https://github.com/adfinis/sbb-fallblatt). **Pas essayé ici.** |
| Autre fabricant ou autre contrôleur | Non. |

## Démarrer

1. Télécharge l'installateur dans les
   [versions publiées](https://github.com/electronslover08/flapflap/releases)
   (Windows 10 ou 11, sans droits d'administrateur). Il n'est pas signé : si
   Windows affiche « Windows a protégé votre ordinateur », clique sur
   *Informations complémentaires*, puis *Exécuter quand même*. Ensuite, FlapFlap
   propose lui-même les nouvelles versions et les installe en un clic.
2. Relie le PC à la prise DB25 « PC RS232 » du COTAP-I avec un adaptateur
   USB-série **RS232** (pas TTL ni RS485) et un câble croisé. Le brochage est au
   chapitre 4 du mode d'emploi.
3. Suis le **[mode d'emploi](MODE_EMPLOI.pdf)**, en français, allemand, italien et
   anglais : connexion, affichage, réglage des modules, dépannage par symptôme.

Pas de tableau sous la main ? Paramètres > Avancé > « Redémarrer avec le
simulateur », ou `FlapFlap.exe --simulateur`.

```
PC ──USB──► adaptateur USB-série ──RS232 (DB25)──► COTAP-I ──bus──► 8 modules
```

## Ce qui nous a fait perdre du temps

- **Un seul affichage, puis plus rien.** Le contrôleur écrit chaque code à la
  position d'un curseur, et la fin de message (`EOT`) ne le remet pas au début.
  Il faut commencer chaque message par `ERP` (0x0C).
- **RTS levé en permanence.** Avec RTS piloté pendant l'émission, rien ne
  s'affichait.
- **Interrupteur de la carte contrôleur vers le bas.** Vers le haut, c'est le
  mode TEST : le contrôleur ignore le texte reçu.
- **Une question par message.** Avec plusieurs questions à la fois, des
  caractères se perdent et décalent les réponses suivantes.
- **Le tableau passe au bleu après 8 minutes** sans dialogue. Ce délai est dans le
  contrôleur : il faut renvoyer l'affichage ou l'interroger, donc laisser
  l'application ouverte.
- **Bit « AD » permanent.** Notre contrôleur est réglé pour deux faces et
  cherche celle qui n'existe pas. Sans gravité : pour Sierre, FlapFlap ne lit que
  la première ligne des réponses et ne le signale plus.
- **Un moteur vibre après un changement de carte.** La carte d'occasion garde le
  type, l'adresse et le zéro de son ancien module. Remettre le type et
  l'adresse, puis calibrer.
- **« La palette ne répond pas » pour tous les modules, dans Palinc_Test.** Son
  fichier `palinc_test.cfg` doit porter la bonne adresse de COTAPI (020 à
  Sierre) et le multiplexeur `00`.

## Protocole

### Afficher : PC vers COTAP-I

RS232, 9600 bauds, 7 bits, parité paire, 1 stop (7E1).

```
SOH DC2 "020" STX ERP <un code par module> EOT
01  12  30 32 30  02  0C  …                04
```

- `020` est l'adresse du tableau (cavaliers J1).
- Ordre à Sierre : heure, minute, retard, catégorie, via 1, remarque, via 2,
  destination.
- Chaque code est le caractère ASCII d'une palette. 40 positions : `A`…`Z`, `[`,
  `-`, `1`…`9`, `0`, `.` ; 62 positions : `!`…`>`, puis `A`…`_`. Espace =
  neutre, `@` = module absent.
- Question : `SOH DC2 "020" DC3 S0 EOT`. S0 à S4 donnent l'état, R1 à R4 les
  palettes. Les réponses sont expliquées dans l'annexe A du mode d'emploi.

### Régler un module à travers le COTAP-I

Même câble, carte contrôleur en place. C'est le mode « Cotapi » du logiciel
Palinc_Test.

```
message au module : FF <commande> <adresse> [<valeur>]
recodé            : pour chaque octet, quartet haut + 30, puis quartet bas + 30
emballé           : 04 01 12 "020" 14 "F50" 12 "0" "0" 02 <recodé> 0A
réponse           : 06, puis les octets du module, recodés de même
```

| Commande | Rôle | Commande | Rôle |
|---|---|---|---|
| `80` | aller à une position | `90` | lire la position |
| `85` | retour au zéro | `9D` | lire le type |
| `86` | avancer d'une palette | `9E` | lire l'adresse |
| `87` | avancer d'une impulsion | `9F` | lire le n° de série |
| `8B` | « la palette visible est la n° … » | `8D` | **écrire** le type |
| | | `8E` | **écrire** l'adresse |

Types relevés à Sierre : `01` = 40 palettes, `02` = 62 palettes ; `42` = 62
palettes, module de plus de 180 mm. Le détail est dans
[`modules_cotapi.rs`](app/crates/flapflap-core/src/modules_cotapi.rs).

> **Une écriture change la mémoire du module.** Laisse seul branché le module à
> régler : d'après d'autres projets, certaines commandes agissent aussi sur les
> modules d'adresse plus haute. FlapFlap sauvegarde les réglages lisibles, montre
> le message exact et demande confirmation avant d'écrire.

### Régler un module directement sur son bus

Adaptateur USB-RS485 sur le bus des modules, carte contrôleur retirée, 19200
bauds 8N2 : `BREAK FF <commande> <adresse> [<valeur>]`, avec `C0` aller, `C5`
zéro, `C6` pas, `C7` impulsion, `CE` changer d'adresse, `D0` position, `DD` type,
`DF` n° de série. **Pas essayé sur notre tableau.**

## Ce qui est vérifié

| Essayé sur le tableau de Sierre | Simulateur seulement |
|---|---|
| Envoyer des affichages successifs | La relecture corrigée depuis la 0.5.3 |
| Interroger le contrôleur, lire ses réponses | Écrire un n° de série |
| Lister les huit modules et les faire bouger | Restaurer ou calculer une table de calibration |
| Écrire le type et l'adresse d'un module | La liaison directe sur le bus RS485 |
| Calibrer trois modules | « Comme en gare », BINI, la durée et la veille |
| | Tout autre tableau que celui de Sierre, voie 3 |

La table de calibration de nos cartes ne se lit pas : une calibration se refait,
elle ne se restaure pas.

## Ajouter les textes d'un tableau

Un tableau est un fichier JSON : ses modules, leur ordre, et le texte imprimé à
chaque position. Paramètres > Gare et tableau > « Importer des fichiers… » le
contrôle et l'ajoute.

1. Pars d'un exemple : [`valbourg-5.json`](app/donnees-test/panneaux/valbourg-5.json)
   est un tableau inventé, qui emploie toutes les possibilités.
2. Note les textes en faisant défiler chaque module, une position après l'autre.
3. Importe le fichier. S'il est refusé, FlapFlap dit quelle ligne ne va pas.

Le tableau de Sierre est dans le code (`fia_flapflap.py`, `fia_gui.py`) ; après une
modification, relance `py outils/exporter_tables.py` et
`py outils/generer_cas_tests.py`.

Tu as essayé FlapFlap sur un autre tableau ? Dis-le dans un
[ticket](https://github.com/electronslover08/flapflap/issues), avec le type inscrit
sur le contrôleur, le nombre de modules et une photo.

## Contenu du dépôt

| Chemin | Rôle |
|---|---|
| `MODE_EMPLOI.pdf` | Mode d'emploi en quatre langues (source : `outils/mode_emploi/`) |
| `GARES_ET_PANNEAUX.md` | Les 113 gares et leurs types de tableaux |
| `app/` | Application Windows (Tauri 2 : cœur Rust, interface TypeScript) |
| `fia_flapflap.py` | Protocole du COTAP-I et ligne de commande |
| `fia_modules.py` | Protocole du bus des modules et ligne de commande |
| `fia_gui.py`, `lancer_interface.bat` | Première interface, en Python (toujours utilisable) |
| `test_*.py` | Tests Python, avec contrôleur et modules simulés |
| `outils/` | Génération des tables et des licences, captures, vérifications |
| `ARCHITECTURE.md`, `ACCESSIBILITE.md`, `CHANGELOG.md` | Architecture, accessibilité, versions |

## Compiler et tester

Rust 1.91 ou plus, Node 20 ou plus, outils C++ de Visual Studio :

```
cd app
npm ci
npm run tauri build                      exe et installateur, dans app/target/release/
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
npm run check
npm test
```

Python 3 :

```
py -m pip install -r requirements.txt
py fia_gui.py
py fia_flapflap.py --port COM5 afficher --depart 14:32 --categorie Direct --destination Lausanne
py fia_flapflap.py --port COM5 infos
py test_fia_flapflap.py
py test_fia_modules.py
py test_fia_gui.py
py test_tables_app.py
```

Sous Windows, les tests Python qui ont besoin de ports série virtuels sont
sautés ; ils tournent sous Linux.

## Publier une version

Chaque FlapFlap installé lit `latest.json` dans la dernière version publiée et
n'accepte qu'un installateur signé avec la clé privée du projet. Cette clé n'est
pas dans le dépôt : si tu publies ta propre variante, crée la tienne
(`npm run tauri signer generate -- -w flapflap.key`), puis mets ta clé publique et
ton adresse dans `app/src-tauri/tauri.conf.json`, et ton dépôt dans
`outils/publier.py`.

```
py outils/publier.py --notes notes.md              construit, signe et contrôle
py outils/publier.py --notes notes.md --publier    puis publie sur GitHub
```

La page GitHub de la version est sa section dans `CHANGELOG.md` ; `notes.md` est
le texte simple montré dans l'application.

`npm run tauri build` seul construit un installateur sans demander de clé.

## Licence

[MIT](LICENSE) : tu peux utiliser, modifier et redistribuer ce projet, en gardant
la mention de l'auteur. Elle ne couvre ni les marques et logos cités, ni les
composants tiers, qui gardent leur licence (`app/licences/`).

## À savoir

Projet personnel, sans lien avec les CFF ni avec le fabricant du tableau. Les
noms et logos cités appartiennent à leurs propriétaires. Aucune garantie : tu
interviens sur ton matériel à tes risques. La documentation d'origine du
fabricant n'est pas dans ce dépôt et ne peut pas être fournie.
