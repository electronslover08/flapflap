# Icônes de l'application

- Origine : Fluent UI System Icons, paquet npm `@fluentui/svg-icons` **1.1.346**,
  variante `_20_regular` (20 × 20, trait fin), fichiers recopiés tels quels dans
  `svg/` sous leur nom sans suffixe (`navigation_20_regular.svg` → `navigation.svg`).
- Exception : `airplane_filled`, `bed_filled`, `food_filled`, `vehicle_bus_filled` et
  `vehicle_car_filled` sont les variantes pleines `_20_filled` du même paquet. Elles servent aux
  pictogrammes des palettes (`palettes/pictogrammes.ts`), pas aux boutons.
- Licence : MIT, Copyright (c) 2020 Microsoft Corporation — voir `LICENCE.txt`.
- Le paquet n'est **pas** une dépendance du projet : seules ces icônes sont livrées.
  Pour en ajouter une : installer le paquet dans un dossier temporaire, copier
  `icons/<nom>_20_regular.svg` dans `svg/<nom>.svg`, l'ajouter au type `Icone` de
  `icones.ts` (le test `icones.test.ts` vérifie que chaque nom a son fichier).
- Rendu : `icones.ts` lit le tracé (`d`) de chaque fichier à la compilation (Vite)
  et crée un `<svg>` local, `fill="currentColor"` : la couleur suit le thème.
  Aucune police d'icônes système (absente de Windows 10), aucune ressource distante.
