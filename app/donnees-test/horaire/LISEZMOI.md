# Réponses enregistrées de l'horaire

Pour les tests sans réseau de « Comme en gare » (`flapflap-core/tests/horaire.rs`, `src-tauri/src/gare.rs`) et pour `--capture`.
Source : `transport.opendata.ch`, horaires publics. « Timetable data: opentransportdata.swiss ».

- Relevées les 27 et 28 décembre 2026. L'heure de la requête est l'« instant présent » à donner au test.
- **Réduites** : seulement les champs que l'application demande (`fields[]`), un train par ligne, valeurs inchangées. « n sur m » : des trains entiers ont été retirés.
- **`_modifie`** : une valeur a été changée à la main. Ces fichiers ne prouvent rien sur l'API.
- Les requêtes ont toutes `transportations[]=train&showCancelled=1`.

## Réponses réelles

| Fichier | Requête | Contenu |
|---|---|---|
| `sierre_ir95_2228` | départs de Sierre, `datetime=2026-12-28 22:20` | IR 95 de 22:28, voie 3, vers Genève ; pas de temps réel |
| `sierre_soir_temps_reel` | départs de Sierre, le 27 à 22:31, 15 sur 40 | temps réel nul, 0 et 1 min ; dernier train de la nuit, premier du matin |
| `sierre_aucun_depart` | départs de Sierre, `datetime=2027-06-01 12:00` | aucun train, code 200 |
| `zuerich_suppression` | départs de Zürich HB, le 27 à 22:36, 3 sur 100 | IR 13 de 23:08 supprimé ; voie double « 41/42 » |
| `bern_voies_secteurs` | départs de Bern, le 27 à 22:36, 5 sur 101 | voies « 13AB », « 5A-C », « 12D-F » |
| `olten_retard_apres_heure_sans_datetime` | départs d'Olten, le 27 à 23:01, 3 sur 12 | l'IC 1 de 23:00, 11 min de retard et encore à quai, a disparu |
| `olten_retard_apres_heure_avec_datetime` | les mêmes, `datetime=2026-12-27 22:58`, 5 sur 6 | le même train, retrouvé |
| `winterthur_destination_passee` | départs de Winterthur, le 28 au matin, 4 sur 60 | IR 13 : `to` = St. Gallen, d'où le train vient ; S 24 : `to` = Thayngen, après la fin de la liste |
| `winterthur_parcours_3256` | `/trip` de cet IR 13 | parcours entier, Sargans – Zürich HB par St. Gallen |
| `arrivees_zuerich_terminus_et_changement_numero` | `type=arrival` à Zürich HB, `datetime=2026-12-28 07:00`, 14 sur 101 | terminus, passages, trains qui changent de numéro |
| `arrivees_geneve_aeroport_terminus` | `type=arrival` à Genève-Aéroport, `datetime=2026-12-27 22:45` | quatre terminus, dont le RE 34 de 23:00 déjà arrivé |
| `arrivees_geneve_aeroport_sans_datetime` | les mêmes sans `datetime` | ce RE 34 a disparu |
| `erreur_id_inconnu_http200` | `id=9999999` | `station` nul, code 200 |
| `erreur_id_texte_http200_autre_gare` | `id=abc` | une autre gare répond, code 200 |

## Cas fabriqués

| Fichier | Valeur changée |
|---|---|
| `sierre_retard_25min_modifie` | IR 95 : `delay` 25, heure réelle 22:53 (5 trains sur 12) |
| `sierre_a_l_heure_modifie` | IR 95 : `delay` 0 (5 sur 12) |
| `sierre_suppression_modifie` | IR 95 : `cancelled` vrai (5 sur 12) |
| `sierre_changement_voie_modifie` | IR 95 : `prognosis.platform` « 2 » (5 sur 12). **Forme jamais observée** : l'API a toujours donné une valeur nulle |
| `sierre_voie_3_sans_train_modifie` | les 4 départs de la voie 3 retirés |
| `arrivees_sierre_terminus_voie_3_modifie` | le R 91 de 23:08, voie 3, finit à Sierre |
| `departs_sierre_terminus_voie_3_modifie` | le même train retiré des départs |
