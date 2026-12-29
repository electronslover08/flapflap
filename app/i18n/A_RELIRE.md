# Traductions à relire

| Fichier | Langue | État |
|---|---|---|
| `fr.json` | Français | **Référence** (textes de l'application ; le Rust en rend le français pour le journal sur disque, les tests et les trames d'or) |
| `de.json` | Allemand (Suisse) | **À relire** — traduit par Claude (lot 3, 16.11.2026), aucune relecture humaine |
| `it.json` | Italien (Suisse) | **À relire** — idem |
| `en.json` | Anglais | **À relire** — idem |

Toutes les clés des trois traductions sont « à relire ». Une relecture par un
locuteur natif, idéalement qui connaît le matériel ferroviaire, est
nécessaire avant toute diffusion.

**Ajoutées en 0.7.0, traduites par Claude, jamais relues** : `maj.*`, `reglage.mises_a_jour.*`,
`parametres.section.mises_a_jour` ; textes changés : `confidentialite.intro`, `apropos.mises_a_jour`,
`parametres.confirmer.message`.

**Ajoutées en 0.8.0, traduites par Claude, jamais relues** (365 clés) : `info.*` (description au
survol de chaque bouton, et raison quand il est grisé), `panneau.*` (dont `panneau.quitter.*`), `gare.*`, `obsoletes.*`, `apercu.comme_gare`,
`palette.numero`, `palette.obsolete`, `selecteur.nom_obsolete`, `liste.option_obsolete`, `liste.cachees`,
`liste.montrer_cachees`, `liste.devenue_*`, `raccourci.obsolete`, `raccourci.action.obsolete`, `module.*_n`,
`module.via`, `module.autre`, `affichage.bini*`, `affichage.effacer_info`, `affichage.au_tableau`,
`operation.bini`, `service.bini*`, `service.panneau_choisi`, `fenetre.titre_panneau*`, `fenetre.titre_sans_tableau*`, `cotapi.*_panneau`,
`reglage.disposition.palettes_obsoletes*`, `reglage.gare.*`, `reglage.general.langue.systeme`,
`parametres.panneau`, `assistant.panneau.*`, `action.panneau`, `apropos.horaire`,
`confidentialite.panneaux`, `confidentialite.modules`, `diagnostic.texte_masque`, `assistant.test.suivi`, `affichage.sans_textes`,
`preferences.refusee`, `preferences.sans_copie`, `reglage.affichage.*`, `info.affichage.veille.*`, `info.duree.*`, `veille.*`,
`service.veille*`, `parametres.maintenir_effet`, `commun.minutes` ; textes changés : `aide.affichage.texte`, `aide.modules.texte`,
`apercu.voie`, `affichage.effacer`, `operation.effacement`, `palinc.module_sierre`, `palinc.reparer_aide`,
`reparer.choisir_place`, `parametres.confirmer.message`, `confidentialite.intro`,
`apropos.description`, `assistant.accueil.texte`, `programmer.confirmer.message`, `parametres.annule`,
`parametres.maintenir_aide`.

**Changées en 0.8.1, traduites par Claude, jamais relues** : `affichage.suivi_en_cours` (nouvelle) ;
textes changés : `aide.affichage.texte`, `affichage.maintenant`, `affichage.effacer`, `affichage.bini`, `affichage.bini_tenue`,
`reglage.disposition.details_techniques.aide`, `panneau.ordre.message_nombre`, `gare.apercu`, `info.envoyer`,
`info.panneau.choisir`.

**Ajoutée en 0.8.2, traduite par Claude, jamais relue** : `gare.retard_court`.

**Ajoutées en 0.8.3, traduites par Claude, jamais relues** : `panneau.mot*`, `info.panneau.mot`,
`service.code_appris`, `service.code_contredit`, `cotapi.r1.codes`, `cotapi.r2.codes`, `cotapi.r2.aucun_relu`, `cotapi.r4.codes`,
`cotapi.module_non_relu` ;
textes changés : `parametres.annule`, `parametres.confirmer.message`, `info.param.annuler`, `info.param.section_panneau`.

**À relire en premier** : la consigne « ne coupe pas le courant » (`reparer.confirmer.message`,
`programmer.confirmer.message`), refaite en allemand, en italien et en anglais le 28.12.2026. En allemand, 25 autres textes
ont changé ce jour-là : tutoiement, « Anzeiger » pour le tableau, « Blatt » dans les phrases, « Einrichtungsassistent ».

Contrôle automatique de ces clés, 28.12.2026 : ni « ß », ni tutoiement en allemand, ni forme de
politesse en italien, ni guillemets français en anglais, aucun texte resté en français.

**Relecture par Claude, 17.11.2026** (pas un locuteur natif) :
- contrôles automatiques des 716 clés d'alors et des documents juridiques (retirés en 0.6.0) :
  « ß » en allemand suisse, guillemets, typographie française restée,
  tutoiement / vouvoiement, orthographe britannique, mots français restés,
  texte identique au français, longueur anormale : aucun écart ;
- lecture en vis-à-vis des clés des lots 5 et 6 (`assistant.*`,
  `raccourci.*`, `action.*`, `juridique.*` (devenu `licences.*`), `apropos.*`, `diagnostic.*`,
  `simulateur.relancer.*`) et des priorités 1 ci-dessous (`aide.*`,
  `cotapi.alerte.*`, `palinc.p00.*`). Corrigé : allemand « : Sie
  ignoriert / Sie startet » (lisible comme le vouvoiement « Sie ») ;
  infinitifs contraires aux conventions (allemand, italien) ; calques
  « Help is behind F1 » / « La guida è dietro F1 » ; description de
  l'assistant devenue incomplète (4 langues).
- Les autres clés n'ont pas été relues une à une.

Priorités :

1. **Sécurité et actions sur le matériel** : `aide.*`, `cotapi.alerte.*`
   (interrupteur TEST, paire MSB), `palinc.p00.*` (30 V, carte retirée),
   `assistant.*` (changement d'adresse, calibration), `affichage.bini*`,
   `panneau.ordre*` (ordre des modules supposé), `gare.*` (« reconstitué »,
   jamais « copie » ; « pas de temps réel » n'est pas « à l'heure »).
2. **Noms de boutons cités entre crochets** : `[Weiter]`, `[Avanti]`, `[Next]`…
   doivent être exactement les libellés des boutons (`palinc.suivant`,
   `palinc.precedent`, `palinc.demarrer`, `liaison.deconnecter`).
3. Journal technique (`cotapi.*`, `service.*`, `liaison.*`, `bus.*`) : sens
   des bits de status (S0-S4) et des relectures (R1-R4).
4. Le reste de l'interface.

## Conventions retenues

| | Allemand | Italien | Anglais |
|---|---|---|---|
| Variante | Suisse : « ss », jamais « ß » | Suisse | Anglais des États-Unis (comme Windows) |
| Guillemets | «…» sans espace | «…» sans espace | “…” |
| Adresse | Vouvoiement (« Sie ») | Tutoiement (comme le français) | Impératif |
| Lieu | Siders, Gleis 3 | Sierre, binario 3 | Sierre, track 3 |

Typographie française (espaces insécables avant « : ; ! ? » et dans « ») :
ajoutée par l'interface au moment de l'affichage, jamais écrite dans les
dictionnaires (le Rust rend le français avec des espaces ordinaires).

## Terminologie

| Français | Allemand | Italien | Anglais |
|---|---|---|---|
| tableau (à palettes) | Anzeiger | tabellone | board |
| palette | Fallblatt (Blatt) | paletta | flap |
| module à palettes | Fallblattmodul | modulo a palette | flap module |
| voie | Gleis | binario | track |
| neutre (position) | neutral | neutra | blank |
| BLEU, BINI (boutons) | BLAU, BINI | BLU, BINI | BLUE, BINI |
| comme en gare | wie im Bahnhof | come in stazione | as at the station |
| obsolète (palette) | veraltet | obsoleta | obsolete |
| relecture | Rücklesen | rilettura | readback |
| envoi seul | nur senden | solo invio | send only |
| maintenir l'affichage | Anzeige halten | mantieni la visualizzazione | keep the display |
| journal (de l'application) | Protokoll | registro | log |
| protocole (Palinc.log) | Modulprotokoll | registro dei moduli | module log |
| protocoler | protokollieren | registrare | record |
| trame | Telegramm | telegramma | frame |
| contrôleur (COTAP-I) | Steuerung | controllore | controller |
| jeu de couleurs | Farbschema | schema di colori | color scheme |

## Jamais traduit

- Noms du protocole et du matériel : SOH, ERP, BREAK, S0-S4, R1-R4, ET, AD,
  LC, PF, TO, FE, OE, PE, FSP0-2, COTAP-I, RS232, RS485, DB25, 7E1, 8N2.
- Inscriptions du matériel : « Betrieb », « Schaltwerk-Daten », « PC RS232 ».
- Palinc_Test, ses fenêtres (00 à 05) et ses boutons PULSE et STEP.
- Contenu des palettes (textes sérigraphiés) et valeurs écrites dans
  Palinc.log (« OK », « Pulses hors limites »).
- Noms des champs du format JSON des jeux de couleurs (`format`, `mode`,
  `clair`, `sombre`, `barre`…), cités dans les messages d'erreur.
- MODE_EMPLOI.pdf (nom de fichier ; le mode d'emploi est dans les quatre langues depuis la 0.8.0).

## Règles pour modifier une traduction

Vérifiées par `npm test` (`src/langues.test.ts`) et `cargo test`
(`tests/messages.rs`) :

- mêmes clés que `fr.json`, mêmes paramètres `{nom}` ; `{module:<12}` garde
  sa largeur (alignement du journal) ;
- pluriels : `one` et `other` en allemand et en anglais ; `one`, `many`,
  `other` en italien et en français (catégories d'`Intl.PluralRules`) ;
- espaces en début de texte conservés (lignes de détail du journal), flèches
  `->` et `<-` en tête conservées (couleur des trames), points de suspension
  finaux conservés (la barre d'état remplace alors le message par
  « Terminé ») ;
- la barre d'état montre la première phrase d'un message : la phrase la
  plus utile en premier.

## Ajouter une langue

1. Copier `en.json` en `<code>.json` (ISO 639-1) et traduire chaque valeur.
2. Ajouter le code à `LANGUES` dans `crates/flapflap-core/src/message.rs`
   (avec `include_str!`) et dans `src/i18n.ts`, et ses règles de pluriel dans
   `categorie_pluriel` (vérifier avec `Intl.PluralRules`).
3. Ajouter le code aux valeurs de `general.langue` dans
   `app/preferences/schema.json`.
4. `cargo test`, `npm test`, captures dans la nouvelle langue
   (`outils/captures.ps1 -Langues <code>`), et une ligne dans ce fichier.
