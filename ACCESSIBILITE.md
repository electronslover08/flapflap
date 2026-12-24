# Accessibilité — application Windows FLAPFLAP (`app/`)

État au lot 6 de la refonte (version 0.2.0, non publiée). Ce document sépare
ce qui est **fait et vérifié** (par quel moyen), ce qui est **fait mais non
vérifié**, et la **liste des essais manuels** à faire au Narrateur de Windows.
Le Narrateur n'a pas été écouté ; ce qu'il lit (arbre UI Automation de la
fenêtre) a été relevé le 17.11.2026 par `outils/verifier_accessibilite.ps1`.

## 1. Fait et vérifié

| Point | Mise en œuvre | Vérifié par |
|---|---|---|
| Tout au clavier | Contrôles natifs (`button`, `select`, `input`, `<dialog>`) ; sélecteurs de palettes : Entrée, Espace, flèche bas, F4 ou une lettre ouvrent la liste, flèches et frappe dans la liste | Code relu ; captures `focus` et `liste` (états, pas la frappe) |
| Raccourcis | Ctrl+Entrée, Ctrl+L, Ctrl+J, Ctrl+,, F1, Ctrl+1 / Ctrl+2, toujours par le vrai bouton (rien s'il est inactif ou caché) ; inactifs dans un dialogue et dans la liste ; `aria-keyshortcuts` et infobulles | `raccourcis.test.ts` ; vraies frappes sur la fenêtre : `outils/verifier_touches.ps1` |
| Focus clavier au lancement | La page a le focus dès l'ouverture : un raccourci marche sans clic | `verifier_touches.ps1` (`document.hasFocus()`) |
| Focus visible | Anneau double façon WinUI (`:focus-visible`), contrastes 3:1 contrôlés | Capture `focus` (clair, sombre) |
| Rechargement impossible | F5, Ctrl+R, Ctrl+Maj+R, Ctrl+F5 et le menu contextuel de WebView2 neutralisés (l'état de la liaison était perdu) | `verifier_touches.ps1` (référence : 4 rechargements sans la protection) |
| Dialogues | `<dialog>` modal du navigateur : focus piégé, Échap ; `aria-labelledby` ; le focus part sur « Annuler » dans une confirmation | `assistant.test.ts`, `parametres.test.ts` ; `verifier_assistant.ps1` (Échap réel) |
| Assistant de démarrage | Le dialogue porte le nom de l'étape (« Bienvenue »…), dont le titre reçoit le focus à chaque étape ; « Étape n sur 5 » en description (`aria-describedby`) ; Tab ne sort jamais du dialogue | `assistant.test.ts` ; captures `assistant-*` ; arbre UI Automation : `verifier_accessibilite.ps1` (vraies frappes Tab) |
| Messages | Barre d'état en `role=status` (rôle « état ») ; alertes du tableau dans une région `role=alert` (rôle « alerte », texte complet en enfant ; le bouton d'alerte remplace la zone `status`) ; bouton d'action hors de la zone annoncée, nommé | Arbre UI Automation : `verifier_accessibilite.ps1` (scénario `alerte`) |
| Lecteur d'écran : ce qu'il reçoit | Vue Affichage : 18 arrêts de tabulation, tous nommés, dans l'ordre En-tête → aperçu → composition (module, texte et n° de chaque palette) → barre d'état ; aucun contrôle visible sans nom | `verifier_accessibilite.ps1` |
| Contrastes | 46 jetons de couleur, 47 paires contrôlées (4,5:1 texte, 3:1 bordures de contrôle et focus), jamais acceptées en silence ; jeu « Contraste élevé » ; mode `forced-colors` de Windows suivi | `design.test.ts`, tests Rust `apparence` ; captures par jeu |
| Taille du texte | 90, 100, 110 ou 125 % (Paramètres > Accessibilité) ; aucun texte coupé à 125 % dans la fenêtre minimale (1100 × 668) | Captures à 125 % (français, allemand) avec détection des textes coupés |
| Animations | Transitions de 150 ms au plus, coupées par `prefers-reduced-motion`, par le réglage « Animations » et en capture | Code relu (`jetons.css`, `composants.css`) ; aucun test |
| Langue | `lang` du document mis à jour à chaque changement de langue ; noms des langues dans leur propre langue (`lang` sur chaque option) | `langues.test.ts` |
| Noms accessibles | Boutons à icône seule nommés (`aria-label` + infobulle) ; sélecteurs : module, texte et numéro de la palette ; liste en `listbox` avec `aria-activedescendant` ; choix segmentés en `radiogroup` | Code relu |

## 2. Fait, non vérifié

- **Écoute au Narrateur** (ou NVDA) : aucune session réelle. L'arbre qu'il
  lit est vérifié (§ 1), pas la voix : moment et formulation des annonces
  des régions `status` et `alert`, lecture en mode balayage, description
  « Étape n sur 5 » (non lisible par l'API UI Automation de .NET utilisée).
- **Mode contraste de Windows** (« Thèmes de contraste ») sur une vraie
  session : seules les captures du jeu « Contraste élevé » de l'application
  ont été regardées.
- **Mise à l'échelle de Windows** 150 % et plus (taille du texte de Windows,
  pas celle de l'application) : non essayée.
- **Loupe de Windows** et commande vocale : non essayées.

## 3. Essais manuels au Narrateur (à faire)

Lancer le Narrateur (Ctrl+Windows+Entrée), puis l'application avec le
simulateur : `FlapFlap.exe --simulateur` (ou Paramètres > Avancé >
« Redémarrer avec le simulateur »). Pour chaque ligne, noter ce qui est lu.

1. **Premier lancement** (dossier de réglages vide, vrai matériel) : le
   dialogue est annoncé sous le nom de l'étape (« Bienvenue ») avec
   « Étape 1 sur 4 » ; Suivant annonce le titre de l'étape suivante.
2. **Assistant, étape Connexion** : la liste des ports, les deux choix de
   liaison (avec leur explication) ; « Tester la liaison » puis le résultat
   (zone `status`) est lu sans déplacer le focus.
3. **En-tête** : Tab depuis le début : Paramètres, Affichage / Modules
   (choix segmenté, flèches gauche / droite), Connecter.
4. **Sélecteurs de palettes** : chaque sélecteur annonce le module, le texte
   et le numéro de la palette ; Entrée ouvre la liste, la flèche bas lit
   chaque option, une frappe filtre, Échap referme et rend le focus.
5. **Envoyer** (Ctrl+Entrée) : le message de la barre d'état est lu
   (« Affiché… » ou une erreur).
6. **Alerte** (simulateur : `mode_test` via les captures, ou interrupteur en
   haut sur le vrai tableau) : l'alerte est lue d'elle-même ; le bouton
   « Voir l'aide » est atteint au clavier et ouvre l'aide.
7. **Liaison perdue** (simulateur débranché) : message lu ; « Reconnecter »
   atteint au clavier.
8. **Page Paramètres** (Ctrl+,) : les sections, la recherche (le nombre de
   résultats ou « aucun résultat » est-il annoncé ?), la pastille « Modifié »
   et « Rétablir » de chaque réglage.
9. **Confirmation** (« Tout réinitialiser ») : focus sur « Annuler », Échap
   referme sans rien changer.
10. **Journal** (Ctrl+J) : la zone est atteinte au clavier et lisible ligne
    par ligne ; elle n'est pas annoncée à chaque nouvelle ligne (voulu :
    `aria-live="off"`).
11. **Vue Modules** : les pages 00 à 05 de l'assistant Palinc, la table des
    modules (lignes sélectionnables au clavier).
12. **Langue** : passer en allemand (Paramètres > Général) ; le Narrateur
    change-t-il de voix (attribut `lang`) ?

Écarts constatés : les noter ici avec la date, puis corriger.
