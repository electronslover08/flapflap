# Architecture de l'application Windows (Tauri 2)

L'application `app/` remplace l'interface CustomTkinter (`fia_gui.py`) par une
application de bureau Windows. Les fichiers Python restent en place : ils
servent de **référence** (spécification fonctionnelle, valeurs de contrôle des
tests) et de **ligne de commande**, et restent utilisables tels quels.

## Vue d'ensemble

```
┌─────────────────────────────────┐  commandes (invoke)   ┌──────────────────────────────┐
│ Interface  app/src  (TypeScript)│ ────────────────────▶ │ Application  app/src-tauri   │
│ vues, sélecteurs, rendu palettes│ ◀──────────────────── │ commandes, événements, thème,│
│ aucun accès au port ni fichiers │  événements (emit)    │ chemins, dialogue, plantage  │
└───────────────▲─────────────────┘                       └──────────────┬───────────────┘
                │ app/tables/flapflap.json (même fichier)                │ Service (fil série)
┌───────────────┴─────────────────┐                       ┌──────────────▼───────────────┐
│ outils/exporter_tables.py       │ ── génère, versionné ▶│ Cœur  app/crates/flapflap-core│
│ depuis fia_flapflap.py, fia_gui │                       │ sans Tauri : protocoles,     │
│ .py, fia_modules.py             │                       │ simulateurs, Palinc, réglages│
└─────────────────────────────────┘                       └──────────────┬───────────────┘
                                                                         │ trait Port
                                                   ┌─────────────────────┴──────────────────┐
                                                   │ PortSerie (crate serialport)           │
                                                   │ ou PortSimule (COTAP-I / bus en mémoire)│
                                                   └────────────────────────────────────────┘
```

## Cœur : `app/crates/flapflap-core`

Aucune dépendance à Tauri : `cargo test -p flapflap-core` compile et teste
sans fenêtre ni WebView, en quelques secondes.

| Module | Rôle | Python d'origine |
|---|---|---|
| `tables` | Lecture de `app/tables/flapflap.json` (une fois) | constantes de fia_flapflap.py / fia_gui.py |
| `cotapi` | Trames `SOH DC2 adr STX ERP codes EOT` et `DC3` questions, analyse, `reponse_valide`, décodeurs S0-S4, R1-R4, alertes | fia_flapflap.py |
| `codes_relus` | Codes que le contrôleur rend autrement que l'application ne les envoie (palette 29 de la catégorie, à Sierre) : appris de R3 après un envoi, traduits dans R2 et R3. Rien n'est appris au moindre doute | — |
| `panneau` | Un tableau : modules, ordre, positions, palettes, BINI, zones colorées. `sierre()` (tables), `generique()` (gare et type sans textes), `importer()` (fichier JSON contrôlé, écrit de façon atomique) ; gares et types d'après `app/tables/gares.json` | — |
| `horaire` | « Comme en gare » : adresse des requêtes, lecture tolérante des réponses de transport.opendata.ch, choix du train, traduction en positions de palettes, terminus et BINI, prochaine requête. Aucun accès au réseau : données et heure lui sont données | — |
| `json_strict` | Lecture JSON qui refuse une clé écrite deux fois (préférences, tableaux) | — |
| `port` | Trait `Port`, `PortSerie` (serialport 4.10), format « 7E1 », `PiloteRts`, liste des ports | `Serial`, `PiloteRTS` |
| `horloge` | Horloge réelle ou virtuelle ; `DateHeure` fournie par l'application | `time` |
| `liaison` | `Liaison` : envoi, lecture jusqu'à EOT (écho retiré), une question par message, 3 essais, BREAK | `Liaison` |
| `bus_modules` | `BREAK FF cmd adr [val]`, lectures, aller, pas, calibration, adresse, recherche | fia_modules.py |
| `palinc` | Assistant fenêtres 00/01/03/04/05 (machine à états), Palinc.log | vue Modules de fia_gui.py |
| `reglages` | Validation, lecture tolérante, écriture atomique | `valider/charger/ecrire_reglages` |
| `preferences` | `preferences.json` d'après `app/preferences/schema.json` : validation clé par clé, sauvegarde si corrompu ou futur, migrations, écriture atomique. `Registre` : relit le fichier sous un verrou entre processus et n'écrit que ce que cette fenêtre a changé | — (propre à l'application) |
| `apparence` | Jetons et jeux de couleurs (`app/apparence/`) : validation d'un jeu (refus motivé), contraste WCAG, jeu actif | — |
| `message` | Messages à clé + paramètres, construits par `msg!` (tout le cœur : C8) ; quatre dictionnaires `app/i18n/*.json` (`include_str!`), rendu par langue et pluriels, langue du système ; `Display` = français de référence (journal sur disque, tests, trames d'or) | — |
| `simulateur` | `PortSimule` + COTAP-I (curseur persistant) + bus de modules + `Muet` | `CotapiSimule`, `BusSimule` (tests) |
| `diagnostic` | Rapport texte (versions, réglages, préférences, fin du journal, plantage), dossier d'utilisateur remplacé par `%USERPROFILE%` | — |
| `service` | Fil série : opérations, tableau courant et blocages, maintien, durée et veille, annulation, perte de liaison | `_lancer`, `_maintien`... |

## Application : `app/src-tauri`

| Fichier | Rôle |
|---|---|
| `main.rs` | Arguments (`--simulateur`, `--reglages`, `--capture`), instance unique (vrai matériel seulement, greffon officiel), préférences et fond du jeu actif avant affichage, position et taille restaurées si visibles, fermeture en deux temps, journal de plantage |
| `build.rs` | Empreinte, date et état « modifié » du commit git (À propos, diagnostic) |
| `fenetre.rs` | Accent de Windows (`UISettings`, événement `accent` à chaque changement), couleurs de la barre de titre (`DwmSetWindowAttribute`, Windows 11 ≥ 22000), langues préférées de Windows (`GetUserPreferredUILanguages`), version de Windows (registre), géométrie acceptée |
| `commandes.rs` | Commandes fines vers le service (`spawn_blocking`), thème, choix de fichier natif, export / import de jeux et de tous les paramètres (validés par le cœur, tout ou rien), export du diagnostic, Explorateur, `definir_langue` (titre de la fenêtre traduit), `relancer` (avec ou sans simulateur) ; erreurs : messages à clé ; `simulateur` (pannes provoquées) et `temoin_capture`, refusées hors `--simulateur` / `--capture` |
| `maj.rs` | Mises à jour (`tauri-plugin-updater`) : recherche, téléchargement avec progression, installation. Le fil série est réservé d'abord (`Service::reserver_arret` : refus pendant une opération ou modules connectés, tableau déconnecté), puis l'installateur est lancé et l'application se ferme. Refusé avec `--simulateur` |
| `panneaux.rs` | Commandes du choix du tableau : liste des gares, aperçu, choix (écrit aussitôt dans les préférences), import d'un dossier ou de fichiers, accord sur l'ordre, titre de la fenêtre, reprise au démarrage |
| `gare.rs` | Fil de « Comme en gare » : requêtes (`reqwest`, seulement après un clic), réessais, écart d'horloge, envoi par le service, événement `gare` |
| `sortie.rs` | `impl Sortie` : événements Tauri (`journal` : `{ heure, message, niveau }`, `alertes` : messages), heure locale (GetLocalTime) |
| `chemins.rs` | `%APPDATA%\FlapFlap\` : réglages, Palinc.log, crash.txt ; avec `--reglages <f>`, tout va dans le dossier de `<f>` |

Capacités de la fenêtre : `core:event:default` seulement ; CSP `default-src
'self'` (reprises de l'app de sauvegarde). L'interface ne touche ni au port
série ni aux fichiers.

## Interface : `app/src`

| Fichier | Rôle |
|---|---|
| `main.ts` | Classe `App` : en-tête (sélecteur segmenté des vues, pastille d'état, Connecter), Paramètres, barre d'état, logique des boutons (de fia_gui.py), réglages |
| `api.ts`, `types.ts` | Commandes et événements typés (miroir des structures Rust) |
| `tables.ts` | Import typé du JSON des tables ; libellés des modules et cas spéciaux (neutre, absent) traduits |
| `i18n.ts` + `app/i18n/{fr,de,it,en}.json` | Textes de l'interface : `t(clé, paramètres)`, `m()` (message gardé en code), pluriels (`Intl.PluralRules`), typographie française au gabarit seul, `traduireMessage` (messages du Rust), langue du système, pseudo-localisation (mode développeur), changement à chaud |
| `apparence/couleur.ts`, `apparence/theme.ts` | Calculs de couleur (sRGB, OKLCH, contraste WCAG, corrections), jeux, accent dérivé, application des jetons sur `:root` |
| `maj.ts` | Bandeau et carte des mises à jour : question posée avant toute requête, une recherche automatique par ouverture, raison affichée quand l'installation est impossible |
| `preferences.ts` | Préférences d'après `app/preferences/schema.json`, validées avant l'envoi, enregistrées 500 ms après la dernière modification |
| `vues/parametres.ts` | Page Paramètres (lot 4) : navigation des sections, recherche, annuler, réinitialiser (section, tout) ; sections fournies par l'App |
| `vues/apparence.ts` | Section Apparence (intégrée) : mode, jeux, accent, barre de titre, contrastes, jeux personnalisés (éditeur, export, import) |
| `styles/` | Design system : `jetons.css` (structure : rampe, espacements, hauteurs, rayons, ombres, durées), `couleurs-windows.css` (jeux clair/sombre, jetons `--c-*`), `base.css`, `composants.css`, `vues.css` |
| `icones/` | Icônes SVG Fluent UI System Icons (MIT, `LICENCE.txt`, `SOURCE.md`) ; `icone(nom)` crée un `<svg>` en `currentColor` |
| `palettes/rendu.ts` | **Seul** module de rendu : plan de dessin pur + exécution canvas ; tableau à composer, tableau relu, liste, aperçu des Paramètres. `elargi` : le boîtier prend toute la largeur (vue Affichage). Ne dépend d'aucun thème : fond autour du boîtier transparent, titres en HTML |
| `palettes/pictogrammes.ts` | Pictogrammes écrits entre crochets dans un fichier de tableau (« [avion] »), dessinés avec les icônes Fluent |
| `panneau.ts` | Tableau courant, reçu du Rust : modules, noms, palettes, BINI, place de chaque module |
| `palettes/ajuster.ts`, `filtre.ts` | Taille du texte (mesure injectée) ; recherche sans accents |
| `composants/` | Tableau à composer, un bouton par module (`tableau_compo.ts`), sélecteur + liste de palettes, dessin d'un tableau (toile seule), journal, champ numérique, sélecteur segmenté, calques, ligne de réglage d'après le schéma (`reglage.ts`), confirmation `<dialog>` (`dialogue.ts`), choix de la gare et de la voie (`choix_panneau.ts`), description au survol et raison d'un bouton grisé (`infobulle.ts`) |
| `vues/affichage.ts` | Tableau à composer et, avec relecture, tableau relu R2 dessous (écarts en texte), en pleine largeur ; ils se partagent la hauteur, rien ne défile (contrôlé par `capture.ts`). Pendant « Comme en gare », le tableau montre le train et ses cases ne s'ouvrent plus |
| `vues/suivi.ts` | Bandeau de « Comme en gare » : train suivi, retard, messages, BINI automatique |
| `vues/modules.ts` | Assistant en 5 étapes (fenêtres 00-05 de Palinc_Test), liste des modules, essai de position |
| `statut.ts` | Ce qui monte du journal vers la barre d'état ; action proposée par clé de message (`actionStatut`) |
| `raccourcis.ts` | Raccourcis clavier (fonction pure touche + contexte → action, exécutée par le vrai bouton) ; touches du navigateur neutralisées |
| `vues/assistant.ts` | Assistant de démarrage (`<dialog>`, étapes en données) : langue, mode, gare et tableau, sécurité, port, liaison, test sans affichage, essai au simulateur |
| `licences.ts` | Licences tierces (`app/licences/*.txt`, générées par `outils/generer_licences.py`), chargées à la demande |
| `composants/document.ts` | Visionneuse `<dialog>` (licences tierces) |
| `capture.ts` | Scénarios des captures d'écran (simulateur seulement), témoin d'état pour `outils/captures.ps1` |

## Flux des données

**Afficher un départ.** Sélecteur → `App.composer()` → commande `composer`
(trame lisible + hexa calculées en Rust, aucune copie du protocole en TS) →
« Envoyer » → commande `afficher` → `Service::executer` → fil série :
questions éventuelles (relecture), `Liaison::envoyer`, vérification R1/R2/R3 →
événements `journal`, `alertes`, `relu` → barre d'état, journal, tableau relu
relu. Le résultat de la commande arrive à la fin de l'opération.

**Une seule opération à la fois.** Le service refuse aussitôt une opération
demandée pendant une autre (« Une opération est déjà en cours. ») et publie
l'état `occupe` (boutons grisés). « Arrêter » une recherche lève un drapeau
lu entre deux adresses.

**Tableau choisi.** Le Rust décide : l'interface demande `choisir_panneau`, reçoit
la description du tableau et redessine tout. Le choix est écrit dans les
préférences par cette commande, et par elle seule. Fichier manquant, refusé ou
choix illisible : le service bloque tout envoi et toute écriture, jamais de retour
à Sierre. Un tableau dont l'ordre des modules ou le nombre de palettes est supposé
demande un accord, retenu avec l'empreinte de sa disposition (`cle_ordre`). Hors
de Sierre, deux verrous refusent les écritures dans les modules : avant l'action,
et au plus près du port.

**Comme en gare.** Clic → `gare_demarrer` → fil de `gare.rs` : requête, puis
`horaire` choisit le train et ses positions → `Service::executer_suivi` avec un
jeton. Toute commande manuelle change le jeton : l'envoi du suivi est alors refusé
et le suivi s'arrête. La trame ne part que si elle change. Un retard de moins de
3 minutes (`RETARD_MONTRE`) laisse le module au bleu ; seul le bandeau le dit.

**Maintien.** Entre deux opérations, le fil série attend l'échéance : renvoi
de la dernière trame toutes les 3 min (envoi seul) ou S0 chaque minute et
renvoi si PF ou TO (relecture). Les réglages de l'interface (liaison,
maintien, durée, veille, adresse) lui sont transmis dès qu'ils changent
(`parametres`).

**Relecture programmée.** « Envoyer » attend le délai « Vérifier après », puis
relit R1 et R2 : le port est occupé pendant ce temps. Après BINI, le bleu et un
train suivi, le fil série note seulement l'échéance (`Fil.relecture`) et relit
quand elle arrive ; les boutons restent libres, et un nouvel envoi remplace la
relecture prévue. Rien de tout cela en envoi seul.

**Durée et veille.** Les 8 minutes avant le bleu sont dans le contrôleur. Une
durée choisie est comptée par le fil série depuis le dernier envoi fait à la
main ; à la fin, il envoie le bleu ou BINI par les mêmes fonctions que les
boutons, avant tout renvoi du maintien. Pas de compte pour le bleu ni pour BINI.
Avec « Comme en gare », il continue jusqu'au premier envoi du suivi : un horaire en
panne ne laisse pas l'affichage sans limite. Maintien et veille parlent à l'adresse
qui a reçu l'affichage, même si le réglage a changé depuis. Après 8 minutes sans
dialogue, l'affichage a pu disparaître : recocher « Maintenir » ne le ramène pas.

**Fermeture.** La croix émet `fermeture` ; l'interface enregistre les
réglages puis appelle `quitter` (sortie forcée après 3 s sinon).

## Une seule source pour les tables

`outils/exporter_tables.py` importe les fichiers Python et écrit
`app/tables/flapflap.json` : codes, textes, **rendu résolu de chaque position**
(résultat de `style_palette` + `texte_palette` : fond, couleur, italique, œil,
zone « R », cartouche Lyria), entrées de recherche, disposition SER,
tables Palinc, constantes et textes d'aide. Le JSON est **versionné** : le
build ne demande pas Python. `test_tables_app.py` échoue si le JSON ne
correspond plus aux fichiers Python. Les constantes scalaires restent des
`const` Rust, vérifiées égales au JSON par un test.

`outils/generer_cas_tests.py` produit `app/donnees-test/cas_python.json` avec
les fonctions Python elles-mêmes : les tests Rust et TypeScript s'y comparent.

`app/tables/gares.json` donne les gares publiques et leurs types de tableaux ;
`outils/generer_gares.py` en tire `GARES_ET_PANNEAUX.md`. Il donne aussi le mot de la
plaque de voie (« Voie », « Gleis »), absent s'il n'est pas confirmé ; la préférence
`panneau.mots_voie` passe devant, pour le dessin seulement. Les textes des palettes
des autres gares ne sont pas dans le dépôt : ils s'importent, et les tests
emploient une gare inventée (`app/donnees-test/panneaux/`).

## Choix et raisons

| Choix | Raison | Autre option écartée |
|---|---|---|
| Crate cœur sans Tauri | Tests rapides sans WebView ; logique réutilisable (ligne de commande) | Tout dans `src-tauri` : chaque test compile Tauri |
| Port derrière un trait, simulateurs en mémoire, horloge virtuelle | Tests de bout en bout sous Windows (pas de pty) ; 256 adresses en 0,02 s | Ports virtuels com0com (pilote à installer) |
| Un fil série dédié | `serialport` est bloquant ; une opération à la fois est la règle du protocole | `tokio-serial` asynchrone : plus de dépendances, aucun gain |
| Événements pour journal/état, commandes pour les résultats | Journal, maintien et perte de liaison naissent hors de toute commande | Un `Channel` unique ouvert au démarrage |
| Assistant Palinc en Rust | Testé avec le bus simulé ; séquences série d'un bloc | État en TypeScript |
| Canvas 2D pour les palettes | Portage direct de `dessiner_palette`, mesure du texte synchrone, plan testable | SVG : mesure seulement après insertion |
| Popovers « manual » positionnés en JS | Couche supérieure sans calques maison ; fermeture maîtrisée | `popover="auto"` : 2e clic sur le bouton ambigu |
| Mode par `set_theme` de la fenêtre, couleurs par jetons posés en JS | Mode : une seule source (`theme` de reglages.json) pour la barre native et `prefers-color-scheme` ; couleurs : jeux JSON lus par Rust et TS, appliqués avant l'affichage | Feuilles CSS par thème `[data-theme]` : couleurs recopiées, pas de jeu personnalisé |
| Couleurs dérivées en OKLCH | Luminosité perceptuellement régulière, teinte stable ; contraste vérifié après chaque dérivation | HSL (non perceptuel), `color-mix()` à l'exécution (contraste non contrôlable avant application) |
| Préférences dans un fichier séparé | reglages.json reste au schéma 1 de Python ; schéma JSON unique pour Rust et TS | Clés ajoutées à reglages.json : effacées par Python |
| Réglages dans le fichier de l'interface Python | Même composition et même port pendant la validation ; schéma identique | Fichier séparé |
| Palinc.log dans `%APPDATA%\FlapFlap\` | Un exe installé cache son dossier ; bouton « Ouvrir le dossier » | À côté de l'exe (comme Palinc_Test) |
| Mises à jour par le greffon officiel de Tauri, fichier `latest.json` joint à la dernière version publiée | Rien à héberger ; paquet signé (minisign), clé publique dans l'exe, numéro de version lié à la signature (`requireSignedVersion`) : un ancien paquet ne passe pas pour un nouveau | Interroger l'API de GitHub : 60 requêtes par heure et par adresse IP, et signature à vérifier soi-même |
| Un tableau = un fichier JSON contrôlé | Ajouter une gare sans recompiler ; les textes restent hors du dépôt public | Tables dans le code : une version par gare |
| Horaire par transport.opendata.ch, sans clé | Gratuit, temps réel et voies ; une à deux requêtes par minute, seulement après un clic | Un service à clé personnelle : chaque utilisateur devrait en demander une |
| Mode `--simulateur` livré | Essais sans matériel, captures d'écran ; réglages à part | Simulateurs réservés aux tests |

## Faits vérifiés (source ou mesure)

- serialport 4.10.1 : RTS/DTR par `EscapeCommFunction`, BREAK par
  `SetCommBreak`/`ClearCommBreak` ; à l'ouverture sans contrôle de flux, RTS et
  DTR sont bas (pyserial lève RTS) : réglés juste après l'ouverture.
- Tauri 2.12 : `set_theme` → tao → WebView2 `SetPreferredColorScheme`
  (vérifié aussi à l'écran) ; `minWidth/minHeight` = zone client.
- `thread::sleep` : < 1 ms d'erreur (1 ms → 1,53 ms ; 50 ms → 50,31 ms).
- Fenêtre : 1100 × 668 de zone client minimum = 1100 × 700 avec la barre de
  titre (31 px à 100 %) ; tient dans 1366 × 768 (zone de travail 720 px).

## Ce qui reste à valider sur le vrai matériel

BINI, « Comme en gare », durée et veille, relecture avec un autre tableau, et tout
tableau autre que celui de Sierre, voie 3.

Affichage réel par le COTAP-I (RS232, RTS levé, ERP), effet du BREAK, mode
« RTS pendant l'émission » (RTS retombe jusqu'à 50 ms plus tôt qu'avec
Python), bus RS485 réel (écho, BREAK de 50 ms, délais à 19200 8N2),
`FlushFileBuffers` des adaptateurs, perte de liaison en débranchant l'USB,
installateur sur un autre PC. Aucun port série n'était branché pendant le
développement : le vrai pilote n'a été essayé que sur un port inexistant.
