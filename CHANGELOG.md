# Journal des modifications

Application Windows FLAPFLAP (`app/`). Versions selon
[SemVer](https://semver.org/lang/fr/) : 0.x tant que seul le tableau de Sierre
a été essayé pour de vrai. Une seule source de la
version : `app/Cargo.toml` (`[workspace.package]`), reprise par Tauri et
vérifiée égale à celle de `app/package.json` par un test.

Quatre rubriques : **Ajouts**, **Modifications**, **Corrections**, **Retraits**
(« Ajouté », « Modifié », « Corrigé » et « Retiré » jusqu'à la 0.7.0). Depuis la
0.8.0, la section d'une version est aussi le texte de sa page GitHub
(`outils/publier.py`).

## [0.8.3] — 29.12.2026 (la vraie plaque de voie, une relecture plus juste)

> **Corrigé d'après le vrai tableau.** L'essai du 29.12.2026 à Sierre a montré trois défauts : la plaque de voie était mal dessinée, une palette n'était pas reconnue à la relecture, et le journal parlait d'une deuxième face qui n'existe pas.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="app/captures/relecture-dark-1100x700.png">
  <img src="app/captures/relecture-light-1100x700.png" alt="Le tableau à composer et le tableau relu, avec la plaque de voie bleue">
</picture>

> [!IMPORTANT]
> Seul le tableau de **Sierre, voie 3** (P5v(3), contrôleur COTAP-I) a été essayé pour de vrai. Les corrections de la 0.8.3, elles, n'ont été essayées qu'avec le simulateur.

| | En bref |
|---|---|
| ✨ **Ajouts** | Choisir le mot de la plaque de voie, reconnaître les codes que le contrôleur rend autrement |
| 🔧 **Modifications** | « Voie » ou « Gleis » selon la gare |
| 🐛 **Corrections** | Dessin de la plaque, palette 29 de la catégorie, fausses alertes du journal |
| 🗑️ **Retraits** | La « face 2 » de Sierre |

### ✨ Ajouts

- **Mot sur la plaque** : dans Paramètres > Gare et tableau, choisis « Voie », « Gleis », « Binario », « Gleis/Voie » ou aucun mot. Le choix vaut pour toute la gare et ne change que le dessin : rien n'est envoyé au tableau.
- **Codes appris** : avec la relecture, FlapFlap compare ce qu'il vient d'envoyer avec la mémoire du contrôleur. Un code inconnu est retenu et annoncé dans le journal (« Nouveau code relu »). Au moindre doute, rien n'est retenu.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="app/captures/panneau-mot-dark-1100x700.png">
  <img src="app/captures/panneau-mot-light-1100x700.png" alt="Paramètres, Gare et tableau : le mot de la plaque choisi pour Biel/Bienne">
</picture>

### 🔧 Modifications

- **Le mot suit la gare, pas la langue de l'application** : « Gleis » dans les gares alémaniques, « Voie » dans les gares romandes. Biel/Bienne, Bellinzona et Lugano restent sans mot tant que tu n'en choisis pas un.
- **Après un envoi avec relecture**, FlapFlap pose une question de plus au contrôleur (R3). Ce qui est envoyé au tableau ne change pas.
- **Mode d'emploi** : la nouvelle plaque et le nouveau réglage, dans les quatre langues.

### 🐛 Corrections

- **Plaque de voie** : fond bleu, cadre blanc arrondi, mot en haut à gauche et numéro blanc, aux cotes du vrai tableau. Avant, c'était un carré blanc avec un chiffre noir.
- **Palette 29 de la catégorie (« R Regio »)** : elle n'était pas reconnue après une relecture, car le contrôleur la rend sous un autre code.
- **Une réponse n'est plus refusée en entier** pour un seul code inattendu : FlapFlap montre ce code.
- **Fausses alertes** : une ligne du journal qui contient « ! » (le code de la palette 0) ne passe plus en alerte.

### 🗑️ Retraits

- **« Face 2 » à Sierre** : ce tableau n'a qu'une face, le journal ne parle plus de l'autre. Rien ne change pour les autres tableaux.

## [0.8.2] — 28.12.2026 (les retards à partir de 3 minutes)

> **Les petits retards ne s'affichent plus, comme en gare.** « Comme en gare » montre un retard sur le tableau à partir de 3 minutes.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="app/captures/gare-retard-dark-1100x700.png">
  <img src="app/captures/gare-retard-light-1100x700.png" alt="« Comme en gare » avec un train en retard de 25 minutes">
</picture>

> [!IMPORTANT]
> Seul le tableau de **Sierre, voie 3** (P5v(3), contrôleur COTAP-I) a été essayé pour de vrai, avec la version 0.7.0. Les nouveautés de la 0.8.2 n'ont été essayées qu'avec le simulateur.

### 🔧 Modifications

- **Retard de 1 ou 2 minutes** : le module Retard reste au bleu. Avant, le tableau affichait « env. 1 minute plus tard ».
- **Le bandeau de l'application donne toujours le vrai chiffre** : « retard 2 min (affiché dès 3 min) ».
- **Les palettes « 1 minute » et « 2 minutes »** se choisissent toujours à la main.
- **Mode d'emploi** : la règle des 3 minutes est écrite dans les quatre langues.

## [0.8.1] — 28.12.2026 (un accueil sans défilement)

> **Compose directement sur le tableau.** Les listes de l'accueil ont disparu : tu cliques sur une case du tableau, tu choisis sa palette, et tout tient dans la fenêtre.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="app/captures/relecture-dark-1100x700.png">
  <img src="app/captures/relecture-light-1100x700.png" alt="Le nouvel accueil : le tableau à composer, et le tableau relu dessous">
</picture>

| | En bref |
|---|---|
| ✨ **Ajouts** | Composer en cliquant sur le tableau, relecture après BINI, le bleu et « Comme en gare » |
| 🔧 **Modifications** | Tableaux en pleine largeur, accueil sans défilement, boutons renommés |
| 🩹 **Corrections** | Trame des détails techniques pendant « Comme en gare » |
| 🗑️ **Retraits** | L'aperçu et les listes de palettes de l'accueil |

> [!IMPORTANT]
> Seul le tableau de **Sierre, voie 3** (P5v(3), contrôleur COTAP-I) a été essayé pour de vrai, avec la version 0.7.0. Les nouveautés de la 0.8.1 n'ont été essayées qu'avec le simulateur.

### ✨ Ajouts

- **Un tableau où tu cliques.** Chaque case ouvre la liste de ses palettes. Une case vide porte le nom de son module, et tout se fait aussi au clavier.
- **BINI, le bleu et « Comme en gare » sont relus aussi.** Avec la relecture, FlapFlap contrôle le tableau après le délai « Vérifier après », comme pour un envoi. Les boutons restent libres pendant l'attente.

### 🔧 Modifications

- **Plus besoin de défiler.** Le tableau à composer et le tableau relu prennent toute la largeur et se partagent la hauteur, même avec le journal ouvert.
- **« Comme en gare » se montre sur le tableau à composer.** Le train suivi prend sa place et les cases ne s'ouvrent plus. Ta composition est gardée : elle revient quand tu arrêtes le suivi. « Envoyer au tableau » attend aussi cet arrêt.
- **« Pas encore relu »** n'est écrit que dans le panneau du tableau relu.
- **Des noms plus clairs** : « Mettre au BLEU » devient « Mettre sur bleu », « Mettre à BINI » devient « Mettre un BINI », et l'horloge devient le bouton « Choisir l'heure réelle », sous le tableau.
- **Beaucoup d'écarts à la relecture** : le texte tient sur deux lignes, la liste entière est au survol.
- **Mode d'emploi** : textes et images du nouvel accueil, dans les quatre langues.

### 🩹 Corrections

- **Détails techniques** : pendant « Comme en gare », la trame est celle du train affiché, et plus celle de ta composition.

### 🗑️ Retraits

- **L'aperçu de l'accueil** : il répétait le tableau à composer. L'aperçu de Paramètres > Gare et tableau reste.
- **Les listes de palettes** sous le tableau, remplacées par les cases.

## [0.8.0] — 28.12.2026 (choix de la gare et « Comme en gare »)

> **Ta gare, ta voie, ton tableau.** FlapFlap ne connaît plus seulement Sierre : 113 gares suisses, un suivi des vrais trains, BINI en un clic, et un mode d'emploi complet en quatre langues.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="app/captures/gare-a-l-heure-dark-1100x700.png">
  <img src="app/captures/gare-a-l-heure-light-1100x700.png" alt="« Comme en gare » : le tableau montre le prochain train de la voie 3 de Sierre">
</picture>

| | En bref |
|---|---|
| ✨ **Ajouts** | Choix de la gare, « Comme en gare », BINI, durée et veille du tableau, palettes obsolètes, mode d'emploi en quatre langues |
| 🔧 **Modifications** | « Effacer » devient « Mettre au BLEU », écran plus clair, écritures réservées à Sierre |
| 🩹 **Corrections** | Relecture, préférences, confirmations en texte agrandi, textes de sécurité |
| 🗑️ **Retraits** | Rien n'est retiré |

> [!IMPORTANT]
> Seul le tableau de **Sierre, voie 3** (P5v(3), contrôleur COTAP-I) a été essayé pour de vrai, avec la version 0.7.0. Les nouveautés de la 0.8.0 et les autres tableaux n'ont été essayés qu'avec le simulateur.

### ✨ Ajouts

#### 🚉 Ta gare et ton tableau

- **113 gares au choix.** Cherche la gare, choisis la voie : l'aperçu, les listes, les envois et la relecture prennent la forme du tableau, de 2 à 4 lignes. Les types que FlapFlap ne sait pas encore piloter sont dans la liste, avec la raison.
- **Sans les textes des palettes, ça marche aussi.** Le tableau se pilote alors par numéro de palette.
- **Importer un catalogue.** Un dossier ou quelques fichiers ajoutent les textes d'autres tableaux. Chaque fichier est contrôlé, et un refus dit pourquoi.
- **Un accord avant le premier envoi**, quand l'ordre des modules ou le nombre de palettes est supposé.
- **Aucun choix oublié.** Une gare cliquée mais pas encore choisie déclenche une question avant de quitter la page ou de se connecter.

#### 🕑 « Comme en gare »

- **Le prochain train de ta voie, d'après l'horaire officiel** : heure, catégorie, gares desservies, destination. Le tableau passe au suivant quand le train est parti.
- **Retards, suppressions, changements de voie.** Le retard s'affiche avec la palette la plus proche ; un train déplacé apparaît sur sa nouvelle voie.
- **BINI automatique au terminus.** Quand un train finit son parcours ici, le tableau montre « Ne montez pas », puis laisse la place au départ suivant, 10 minutes avant.
- **Seulement des textes exacts.** Ce que les palettes ne savent pas dire reste au bleu, et FlapFlap le signale.
- **Tu gardes la main.** Un envoi, le bleu, BINI ou la déconnexion arrêtent le suivi.

#### 🚫 BINI, durée et veille

- **« Mettre à BINI »** : « Ne montez pas » et « svpl. » en un clic, le reste au bleu, jusqu'à ce que tu l'enlèves.
- **Durée de l'affichage** : sans limite, ou de 1 minute à 24 heures.
- **Veille du tableau** : à la fin de cette durée, le tableau passe au bleu ou à BINI, à ton choix. L'application doit rester ouverte et connectée : sinon le contrôleur met tout au bleu après 8 minutes.

#### 🟡 Palettes obsolètes

- **Signalées en jaune, affichées ou cachées** : à Sierre, 88 palettes sont encore dans les modules mais ne sont plus valables. Elles s'envoient toujours, sauf dans BINI.
- **À toi de décider** : une case, dans la liste, rend une palette obsolète ou valable. Un bouton rétablit l'état d'origine.

#### 🧭 Au quotidien

- **Une description sur chaque bouton.** Passe la souris : tu lis ce qu'il fait, son raccourci, et pourquoi il est grisé.
- **Pictogrammes** : avion, voiture, autobus, restaurant et lits se dessinent dans l'aperçu et les listes.
- **Mode d'emploi en français, allemand, italien et anglais**, dans un seul PDF, avec des schémas, un dépannage par symptôme et une page à garder près du tableau. Les traductions n'ont pas encore été relues par des personnes dont c'est la langue.

### 🔧 Modifications

- **« Effacer » s'appelle « Mettre au BLEU »**, parce que c'est ce que fait le tableau. L'envoi est le même.
- **Un écran plus clair.** Les trois actions principales sont ensemble, et un bouton lié à une option ne se montre que si l'option est activée.
- **L'assistant de démarrage a une étape de plus**, pour la gare. Une installation existante garde Sierre.
- **Écrire dans la mémoire des modules reste réservé à Sierre.** Ailleurs, on peut lire un module et le déplacer, pas changer son type, son adresse ni sa calibration.
- **Changer de tableau demande d'être déconnecté** : une composition ne part pas vers le mauvais tableau.
- **Internet** : en plus des mises à jour, FlapFlap interroge `transport.opendata.ch`, une à deux fois par minute, seulement après un clic sur « Comme en gare » et jusqu'à l'arrêt du suivi. Paramètres > Confidentialité dit ce qui est envoyé.
- **Vue Modules plus compacte** : « Réparer » et l'essai d'une position restent visibles sans défiler.

### 🩹 Corrections

- **« Relu : identique » à tort** : l'écran dit maintenant « Pas encore relu » jusqu'à la relecture du dernier envoi, et compare avec ce qui est vraiment parti.
- **Deux fenêtres ouvertes** (tableau et simulateur) : la dernière fermée n'efface plus les réglages de l'autre.
- **Préférences abîmées** : une valeur illisible n'est plus remplacée en silence.
- **Adresse changée après un envoi** : avec la relecture, le maintien continue de parler au tableau qui montre l'affichage. Avant, ce tableau passait au bleu après 8 minutes.
- **« Maintenir l'affichage » recoché trop tard** : un ancien affichage ne revient plus tout seul sur le tableau.
- **Clic pendant un renvoi automatique** : il attend son tour, au lieu d'être refusé.
- **Échap dans un champ de nombre** : la valeur tapée est abandonnée, au lieu d'être appliquée.
- **Texte agrandi** : le titre et les boutons des confirmations ne sont plus coupés.
- **Paramètres** : les interrupteurs ressemblent enfin à des interrupteurs.
- **Textes de sécurité** : la consigne de ne pas couper le courant pendant une écriture est claire dans les quatre langues, et la confirmation dit ce qui a déjà été essayé sur un vrai module.

### 🗑️ Retraits

Rien n'est retiré. La version Python, les raccourcis et tes réglages de la 0.7.0 continuent de marcher.

> [!WARNING]
> **Revenir à la 0.7.0 efface le choix du tableau.** Si tu avais choisi un autre tableau que Sierre, refais ce choix après la remise à jour, avant tout envoi.

<details>
<summary><b>Détails techniques</b></summary>

- **Tableaux** : un fichier JSON par tableau (`app/crates/flapflap-core/src/panneau.rs`) ; les gares et les types publics sont dans `GARES_ET_PANNEAUX.md`. Les textes des autres gares ne sont pas dans ce dépôt.
- **Trames de Sierre inchangées**, à l'octet près (`trames_or.json`). BINI : `01 12 30 32 30 02 0C 20 20 20 20 20 20 24 22 04`.
- **Écritures hors Sierre** : deux verrous, avant l'action et au plus près du port série.
- **Préférences** : écriture sous verrou, par valeurs changées ; `preferences.json.verrou` reste à côté du fichier. Un choix de tableau illisible bloque les envois ; un choix impossible à enregistrer ne change pas de tableau. `reglages.json` n'a aucune clé nouvelle.
- **Horaire** : `reqwest` 0.13, déjà utilisé pour les mises à jour. L'application s'annonce comme `FlapFlap/<version>`.
- **Tests** : 344 en Rust (171 en 0.7.0) et 390 pour l'interface (139 en 0.7.0).

</details>

## [0.7.0] — 24.12.2026 (mises à jour dans l'application)

### Ajouté
- FlapFlap cherche au démarrage si une version plus récente est publiée. Il
  la propose avec ses nouveautés, puis l'installe après un clic :
  téléchargement, contrôle de la signature, fermeture, installation et
  réouverture, sans passer par l'installateur.
- La question est posée avant la première recherche, dans l'assistant de
  premier démarrage ou dans un bandeau. Le choix se change dans Paramètres >
  Mises à jour, où se trouve aussi « Chercher maintenant ».
- Une mise à jour ne démarre jamais pendant une opération, ni quand les
  modules sont connectés. Un tableau connecté est déconnecté d'abord.
- Un paquet qui n'est pas signé par FlapFlap, ou annoncé sous un autre numéro
  que le sien, est refusé.
- Pour qui publie : `outils/publier.py` (construction signée, contrôles,
  publication) et `outils/verifier_mise_a_jour.ps1` (essai complet avec une
  copie séparée de l'application).

### Modifié
- Confidentialité et À propos : la recherche de mises à jour est le seul accès
  à Internet ; GitHub voit alors l'adresse IP du PC.
- Le mode d'emploi décrit les mises à jour.

La 0.6.1 et les versions d'avant ne savent pas se mettre à jour : la 0.7.0
s'installe encore avec son installateur.

## [0.6.1] — 24.12.2026 (première version publique)

### Modifié
- L'aide de la vue des modules renvoie au mode d'emploi.

## [0.6.0] — 24.12.2026

### Retiré
- Mentions légales : conditions d'utilisation, confidentialité et
  avertissements (des brouillons jamais complétés), étape « Conditions
  d'utilisation » de l'assistant et page de licence de l'installateur.
  L'assistant compte quatre étapes ; le rappel de sécurité (230 V) reste.

### Modifié
- À propos : les licences des composants tiers, que ces licences obligent à
  fournir, ont leur propre groupe.

## [0.5.3] — non publiée (relecture du vrai tableau)

Réponses relevées sur le vrai tableau le 24.12.2026 ; correction essayée avec
ces mêmes réponses, sur le matériel simulé.

### Corrigé
- Relecture (R2) : le contrôleur de Sierre est réglé pour 2 faces et rend « ` »
  pour chaque module de la face 2, qui n'existe pas. FlapFlap et la version
  Python rejetaient toute la réponse : « Relu sur le tableau » restait vide.
- Retard, position 25 (« env. 45 minutes plus tard ») : envoyée « Z », elle
  revient « & ». Elle n'est plus lue « code inconnu ».
- R1 avant le premier affichage : la valeur 2 (pas encore contrôlée) est admise.

### Modifié
- Le journal dit que l'erreur de la face 2 est normale à Sierre.
- `--simulateur` répond comme le vrai contrôleur.

## [0.5.2] — non publiée (plus de BREAK inutile)

Essayée seulement avec le matériel simulé.

### Modifié
- Modules par le contrôleur : à [Démarrer], FlapFlap n'envoie plus de BREAK
  quand le contrôleur répond. Palinc_Test l'envoie toujours. Si le contrôleur
  est muet, FlapFlap essaie le BREAK, puis réinterroge le contrôleur.

## [0.5.1] — non publiée (adaptateur qui refuse le BREAK)

Panne constatée sur le vrai tableau le 24.12.2026 ; correction essayée
seulement avec le matériel simulé.

### Corrigé
- Modules par le contrôleur : un adaptateur qui refuse le BREAK (CH340) ne
  coupe plus la connexion. FlapFlap le signale, réinterroge le contrôleur, puis
  continue. Un adaptateur débranché reste une erreur.

## [0.5.0] — non publiée (Palinc_Test par le contrôleur)

Essayée seulement avec le matériel simulé. Les messages viennent du code de
Palinc_Test et n'ont jamais été envoyés à un vrai module.

### Ajouté
- Par le contrôleur, toutes les fenêtres de Palinc_Test : [Suivant], [STEP],
  [PULSE], [Tourner], [Zéro], calibration guidée, protocole, et la fenêtre 02
  (cavalier « Jumper Test »). Le n° de série se modifie.
- « Autres fonctions » : sauvegarder un module, restaurer sa table de
  calibration, écrire une table calculée, tester toutes les positions, lire
  une valeur à l'unité.
- Chaque écriture durable demande une recherche complète, une sauvegarde et une
  confirmation avec les trames exactes ; relecture, arrêt au premier écart.

### Modifié
- [Suivant] de l'étape 2 n'écrit que les réglages qui diffèrent du module ;
  Palinc_Test réécrivait toujours tout, sans demander.
- Après une réparation relue juste, une nouvelle recherche n'est plus exigée.
- Le fichier de sauvegarde porte le type et le n° de série sur des lignes à
  part, pour être relu ; deux sauvegardes dans la même seconde sont gardées.

### Corrigé
- Matériel simulé : un module large de 62 palettes en comptait 40.

### Retiré
- Message « seulement lire, aller et réparer », devenu faux.

## [0.4.0] — non publiée (réparer le module)

Essayée seulement avec le matériel simulé. Les deux messages d'écriture
viennent du code de Palinc_Test et n'ont jamais été envoyés à un vrai module.

### Ajouté
- « Réparer le module » (liaison par le contrôleur) : remet le nombre de
  palettes et l'adresse prévus à Sierre. Recherche complète obligatoire,
  sauvegarde dans un fichier (réglages et table de calibration), trames
  exactes montrées, confirmation, puis relecture de tous les modules. Arrêt au
  premier écart, sans répétition.
- Refus d'écrire si la place est occupée, si un module a une adresse plus
  haute, ou si les modules de même taille ne répondent pas le type prévu.

### Modifié
- Sur le vrai matériel, cette réparation est la seule écriture permise ;
  l'adresse et la calibration en direct restent bloquées.
- La liste « Modules trouvés » montre huit modules sans défiler.

## [0.3.1] — non publiée (module égaré)

Essayée seulement avec le matériel simulé.

### Modifié
- Recherche des modules par le contrôleur : s'il en manque après les adresses
  000 à 015 et 255, elle continue de 016 à 254 (environ 7 min, arrêt possible).
  Un mauvais réglage peut avoir changé l'adresse d'un module. Lecture seule.

## [0.3.0] — non publiée (modules par le contrôleur)

Essayée seulement avec le matériel simulé. Les messages viennent de la lecture
du code de Palinc_Test ; aucun n'a été capturé sur le
vrai tableau.

### Ajouté
- Programmation des modules : liaison « Par le contrôleur », avec le câble de
  l'affichage et la carte contrôleur en place (mode « Cotapi » de
  Palinc_Test). Lecture du type, de la position, du n° de série, de la version,
  de l'adresse, de l'état et du contrôle ; déplacement vers une position.
- À l'ouverture de cette liaison, essai du contrôleur (question S3) : dit si le
  câble marche dans les deux sens.
- Un message par panne : rien reçu, écho, contrôleur sans donnée du module,
  réponse inattendue avec ses octets.
- Valeurs lues ajoutées à `%APPDATA%\FlapFlap\modules-lus.txt`.

### Modifié
- Cette liaison est choisie par défaut dans la vue des modules ; « En direct »
  (RS485, carte retirée) reste disponible.
- Sur le vrai matériel, le changement d'adresse et la calibration sont
  bloqués tant que la lecture n'est pas prouvée. Rien ne change avec le
  simulateur ni dans l'interface Python.

### Connu, pas encore corrigé (liaison directe)
- N° de série calculé poids faible d'abord ; types larges `41` à `43` refusés.

## [0.2.0] — non publiée (refonte, lots 1 à 6)

Rien n'a encore été essayé sur le vrai tableau.

### Ajouté
- Design system Windows 11 (rampe typographique, grille de 4 px, composants
  et états, icônes Fluent UI locales sous licence MIT).
- Thèmes : jeux de couleurs Windows clair et sombre, Contraste élevé, Dracula
  et jeux personnalisés (éditeur, export, import), accent de Windows ou
  libre, contrastes WCAG contrôlés, barre de titre aux couleurs du jeu.
- Langues : français (référence), allemand, italien, anglais (traductions à
  relire), langue de Windows par défaut, changement sans relancer,
  pseudo-langue en mode développeur.
- Page Paramètres : sections, recherche, « Modifié », réinitialisation par
  réglage, par section ou totale, valeurs vérifiées sur le tableau,
  export et import de tous les paramètres.
- Instance unique ; position et taille de la fenêtre retenues.
- À propos : version, build, Windows, WebView2 ; export d'un diagnostic
  sans données personnelles.
- Assistant de démarrage (premier lancement sans port enregistré ;
  relançable depuis Paramètres > Général) : langue, mode, sécurité et
  matériel, port, liaison, test de la liaison sans rien afficher, essai avec
  le simulateur.
- Redémarrer avec le simulateur, ou revenir au vrai matériel
  (Paramètres > Avancé).
- Mentions légales (À propos) : conditions d'utilisation, confidentialité et
  avertissements en quatre langues, **brouillons à faire relire par un
  juriste** ; licences tierces générées (composants Rust par cargo-about,
  dépendances JavaScript, icônes et couleurs).
- Étape « Conditions d'utilisation » dans l'assistant de démarrage
  (acceptation par une case et un bouton) ; une nouvelle version des
  conditions est présentée au démarrage suivant, sans bloquer
  l'application.
- Installateur en français, allemand, italien et anglais (choix de la
  langue) ; page de licence avec les conditions d'utilisation.
- Barre d'état : action proposée à côté d'un message (Actualiser les
  ports, Paramètres de connexion, Reconnecter, Voir l'aide).
- Accessibilité : alertes du tableau annoncées aux lecteurs d'écran ;
  `ACCESSIBILITE.md` (fait, non vérifié, essais au Narrateur).
- Raccourcis clavier : Ctrl+Entrée (envoyer), Ctrl+L (lire l'état), Ctrl+J
  (journal), Ctrl+, (paramètres), F1 (aide), Ctrl+1 / Ctrl+2 (vues) ; listés
  dans l'aide et annoncés aux lecteurs d'écran.

### Corrigé
- « Déconnecter » affichait « Liaison perdue » en rouge (depuis la refonte
  du lot 1) : seule une vraie perte de liaison l'affiche désormais.
- F5, Ctrl+R, Ctrl+Maj+R et Ctrl+F5 rechargeaient l'interface en pleine
  liaison (état perdu) ; le menu contextuel de WebView2 proposait Actualiser,
  Enregistrer sous et Imprimer. Touches du navigateur et menu contextuel
  neutralisés (copier, couper, coller restent au clavier).

### Modifié
- Le cœur Rust envoie des codes de message (traduits par l'interface) ;
  octets envoyés au tableau et texte français du journal inchangés (test
  des trames d'or).
- Le panneau Paramètres devient une page ; confirmations dans l'application
  (plus de boîte de dialogue Windows).
- Barre d'état : première phrase d'un message, texte entier au journal ;
  résumé d'une alerte arrêté au premier « : » ou à la première parenthèse.

### Retiré
- Commande native `confirmer` (remplacée par le dialogue intégré).

## [0.1.0] — 27.10.2026

### Ajouté
- Première application Windows (Tauri 2) : affichage du tableau COTAP-I,
  relecture, maintien, assistant de programmation des modules (Palinc_Test),
  simulateur, build de production et installateur NSIS.
