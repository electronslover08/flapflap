# Gares et panneaux à palettes

Liste des gares suisses qui ont eu des panneaux de quai à palettes (« Fallblatt »), avec le type de chaque panneau. Elle sert à retrouver le tien et à choisir le bon modèle dans FlapFlap (Paramètres > Gare et tableau).

- C'est un relevé d'époque : les documents consultés vont jusqu'à 2017. Beaucoup de ces panneaux ont été remplacés depuis.
- Elle ne contient ni les textes des palettes, ni les plans, ni les adresses, ni les références du fabricant.
- Une erreur, une gare manquante ? Ouvre un ticket avec une photo de la façade.
- Ce fichier est généré par `outils/generer_gares.py` : corrige `app/tables/gares.json`, pas ce texte.

## Lire un nom de type

| Partie | Sens | Exemple : P5v(3) |
|---|---|---|
| `P` | panneau de quai | panneau de quai |
| chiffre | nombre de modules larges (catégorie, via, remarque, destination) | 5 modules larges |
| `v` | module de retard présent | avec retard |
| `e` | lettres séparées en plus des modules larges | non |
| `(n)` | nombre de lignes | 3 lignes |

Chaque panneau a en plus l'heure et les minutes. P5v(3) compte donc 5 + 2 + 1 = 8 modules. Ces règles sont déduites en comparant les panneaux. Le sens exact de `F` (PF5v) et de `A` (PA5) n'a pas été trouvé.

## Disposition des types pris en charge

H = heure, M = minutes, R = retard, ▭ = module large.

| Type | Ligne 1 | Ligne 2 | Ligne 3 | Ligne 4 | Modules | Ordre des modules |
|---|---|---|---|---|---|---|
| P5v(3), PF5v(3) | H M R ▭ | ▭ ▭ | ▭ ▭ | – | 8 | prouvé |
| P5v(2) | H M R ▭ ▭ | ▭ ▭ ▭ | – | – | 8 | supposé |
| P5(3), PA5(3) | H M ▭ | ▭ ▭ | ▭ ▭ | – | 7 | supposé |
| P5(2) | H M ▭ ▭ | ▭ ▭ ▭ | – | – | 7 | supposé |
| P4v(3), PF4(3)v | H M R ▭ | ▭ ▭ | ▭ | – | 7 | supposé |
| P4v(2), PF4(2)v | H M R ▭ | ▭ ▭ ▭ | – | – | 7 | supposé |
| P4v(4) | H M ▭ | R ▭ | ▭ | ▭ | 7 | supposé |
| P4(3) | H M ▭ | ▭ ▭ | ▭ | – | 6 | supposé |
| P3v(2) | H M R ▭ | ▭ ▭ | – | – | 6 | prouvé |
| P3v(2) double | H M R ▭ | ▭ ▭ | H M R ▭ | ▭ ▭ | 12 | supposé |
| P3(2) | H M ▭ | ▭ ▭ | – | – | 5 | supposé |
| P3ev(3) | H M R ▭ | ▭ ▭ | 17 lettres | – | 23 | supposé |
| P2(3) | H M | ▭ | ▭ | – | 4 | supposé |
| P2v(3) | H M R | ▭ | ▭ | – | 5 | supposé |

« Ordre des modules » : la place de chaque module dans le message envoyé au contrôleur. Quand il est supposé, FlapFlap demande une confirmation avant le premier envoi.

**Le type ne suffit pas pour piloter un panneau.** Deux panneaux du même type peuvent utiliser leurs modules autrement : à Wil, le 2e module large d'un P5v(2) montre une remarque ; à Landquart, un via. Les textes imprimés changent aussi d'une gare à l'autre.

Seul le panneau de Sierre, voie 3, a été essayé avec FlapFlap.

## Types non pris en charge

| Type | Raison |
|---|---|
| P0(2) | seule l'heure est à palettes, le reste est peint |
| P6v(3) | de petites palettes d'une autre taille au milieu du tableau |
| P7v(5) | une ligne s'écrit lettre par lettre |
| P7ev(5) | une ligne s'écrit lettre par lettre |
| P11ev(6) | grand tableau à lettres et à secteurs |
| TQ 6L | ancien modèle, disposition inconnue |

## Les 113 gares

Sans indication de voie, toute la gare a le même type. Un astérisque (*) marque un type non pris en charge par FlapFlap.

| Gare | Type et voies | Remarque |
|---|---|---|
| Aarau | P5v(3) |  |
| Affoltern am Albis | P3v(2) |  |
| Aigle | P5v(3) |  |
| Andermatt (MGBahn) | PA5(3) | plan de la gare absent |
| Arth-Goldau | P5v(3) |  |
| Bad Ragaz | P5v(3) |  |
| Baden | P4v(2) : voies 1, 2, 3 ; P4v(3) : voies 4, 5 |  |
| Bassersdorf | P3v(2) |  |
| Bellinzona | P4v(3) |  |
| Bern | P11ev(6)\* : voies 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 13 ; TQ 6L\* : voies 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 13 | ancien (TQ 6L) et nouveau modèle côte à côte ; TQ 6L est peut-être l'ancien nom du P11ev(6) |
| Bern Wankdorf | P3ev(3) |  |
| Bex | P5v(3) |  |
| Biel/Bienne | P5v(3) |  |
| Birmensdorf | P3v(2) |  |
| Brig (CFF) | PF5v(3) |  |
| Brig (MGBahn) | PA5(3) |  |
| Brugg | P4v(2) |  |
| Buchs SG | P5v(2) : voie 1 ; P5v(3) : voies 2, 3, 4 | numéros de voie changés en juin 2007 |
| Bülach | P4v(2) : voies 1, 2, 3 ; P4v(3) : voies 4, 5, 6 |  |
| Burgdorf | P3(2) : voies 1, 4, 5 ; P4(3) : voies 2, 3 |  |
| Chur | P3v(2) : voies 1, 2 ; P5v(2) : voies 5, 7, 8, 9, 10, 11, 12, 13, 14 ; P5v(3) : voies 4, 5, 9, 10 | deux types sur les mêmes voies ; voie 4 à confirmer |
| Delémont | P5v(3) |  |
| Dietikon (Bremgarten) | P3v(2) |  |
| Dietlikon | P3v(2) |  |
| Dübendorf | P3v(2) |  |
| Effretikon | P4v(3) : voies 1, 2, 3, 5, 6 ; P4v(2) : voie 1 | deux types sur la voie 1 |
| Frauenfeld | P5v(2) |  |
| Fribourg | PF5v(3) |  |
| Gelterkinden | P5v(3) |  |
| Genève | P7ev(5)\* : voies 1 à 8 |  |
| Genève-Aéroport | P7v(5)\* |  |
| Glanzenberg | P3v(2) |  |
| Grenchen Süd | P5v(3) |  |
| Gümligen | P3v(2) |  |
| Herzogenbuchsee | P5v(3) |  |
| Interlaken Ost | P4(3) : voies 1, 2, 3, 4, 10 ; P5(3) : voies 5, 7, 8 |  |
| Killwangen-Spreitenbach | P3v(2) |  |
| Konolfingen | P5v(2) : voie 2 ; P5v(3) : voies 3, 4, 5 |  |
| Kreuzlingen | P5v(3) |  |
| La Chaux-de-Fonds | P5v(3) |  |
| Landquart (CFF) | P5v(2) |  |
| Landquart (RhB) | P3v(2) |  |
| Langenthal | P5v(3) : voies 1, 2, 3, 21 ; P3v(2) : voies 22, 23 |  |
| Langnau i.E. | P5v(3) |  |
| Lausanne | P7ev(5)\* |  |
| Lenzburg | P4v(3) : voies 1, 2, 3, 4, 5, 6 ; P3v(2) : voie 11 |  |
| Leuk | P5v(3) |  |
| Lugano | P4v(3) |  |
| Luzern | P5v(3) |  |
| Lyss | P5v(3) |  |
| Martigny | P5v(3) |  |
| Montreux | P5v(3) |  |
| Morges | P4v(3) |  |
| Moutier | P5v(3) : voies 2, 4 ; P3v(2) double : voie 5 | voie 5 : deux P3v(2) dans un seul boîtier, un train au-dessus de l'autre |
| Murten/Morat | P5v(3) |  |
| Neuchâtel | P5v(3) |  |
| Neuhausen | P3v(2) |  |
| Nyon | P5v(3) |  |
| Oberwinterthur | P3v(2) |  |
| Oensingen | P5v(3) |  |
| Olten | P4v(4) |  |
| Ostermundigen | P3v(2) |  |
| Palézieux | P5v(3) |  |
| Payerne | P5v(3) |  |
| Pfäffikon SZ | PF5v(3) |  |
| Rapperswil | P5v(3) : voies 1 à 7 ; P5v(2) : voie 1 | deux types sur la voie 1 ; P4(3) avant fin 2007 |
| Renens VD | P5(3) | aussi noté P5v(3), mais sa façade n'a pas de module de retard |
| Romont | P5v(3) |  |
| Rüti ZH | P5v(3) |  |
| Sargans | P3v(2) |  |
| Schaffhausen | P5(2) |  |
| Schlieren | P3v(2) |  |
| Schwerzenbach | P3v(2) |  |
| Seuzach | P3v(2) |  |
| Sierre/Siders | P5v(3) : voies 1, 2, 3 | voie 3 : essayé avec FlapFlap |
| Sion | P5v(3) |  |
| Solothurn | P5v(3) |  |
| Solothurn (RBS) | P2(3) |  |
| Sonceboz-Sombeval | P5v(3) |  |
| Spiez | P5(3) |  |
| St-Maurice | P5v(3) |  |
| St. Gallen | P5v(3) : voies 1, 2, 3, 4, 5 ; P3v(2) : voies 11, 12, 13, 14 |  |
| Stettbach | P3v(2) |  |
| Thalwil | P5v(3) |  |
| Thun | P6v(3)\* |  |
| Turgi | P4v(3) |  |
| Uster | P3v(2) |  |
| Uznach | P5v(3) |  |
| Vevey | P5v(3) |  |
| Visp | P5v(2) |  |
| Wädenswil | PF5v(3) : voie 1 ; P5v(3) : voies 2, 3 | même disposition sur les trois voies |
| Wallisellen | P4v(3) |  |
| Wettingen | P3v(2) |  |
| Wetzikon | P3v(2) |  |
| Wil SG | P5v(2) : voies 1, 2, 3 ; P5v(3) : voies 4, 5, 6 |  |
| Winterthur | P4v(2) |  |
| Winterthur Grüze | P3v(2) |  |
| Winterthur Seen | P3v(2) |  |
| Yverdon-les-Bains | P5v(3) : voies 1, 2, 3 ; P0(2)\* : quai de Ste-Croix |  |
| Ziegelbrücke | P5v(3) |  |
| Zollikofen (RBS) | P2v(3) |  |
| Zug | P5v(3) |  |
| Zürich Altstetten | P3v(2) |  |
| Zürich Enge | P3v(2) |  |
| Zürich Flughafen | P5v(2) |  |
| Zürich Hardbrücke | P3v(2) |  |
| Zürich HB | PF4(3)v : voies 3 à 18 ; PF4(2)v : voies 21, 22, 23, 24 | les panneaux principaux des voies 3 à 18 (« HA ») sont de grands panneaux à lettres, non pris en charge |
| Zürich Oerlikon | P4v(2) |  |
| Zürich Sihlpost | P4v(3) |  |
| Zürich Stadelhofen | P3v(2) |  |
| Zürich SZU | P2(3) |  |
| Zürich Wiedikon | P3v(2) |  |
| Zürich Wipkingen | P3v(2) |  |
