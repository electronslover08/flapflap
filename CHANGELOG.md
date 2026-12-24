# Journal des modifications

Application Windows FLAPFLAP (`app/`). Versions selon
[SemVer](https://semver.org/lang/fr/) : 0.x tant que l'application ne connaît
que le tableau de Sierre. Une seule source de la
version : `app/Cargo.toml` (`[workspace.package]`), reprise par Tauri et
vérifiée égale à celle de `app/package.json` par un test.

Catégories : **Ajouté**, **Modifié**, **Corrigé**, **Retiré**.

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
- Le mode d'emploi est réécrit pour quelqu'un qui n'a jamais vu ce matériel.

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
