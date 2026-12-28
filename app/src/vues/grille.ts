// Où ranger les sélecteurs de « Composer l'affichage » : comme les modules sur
// le tableau choisi, quelle que soit sa disposition. Calcul pur, testé sans
// navigateur ; la vue Affichage en fait la grille.

import type { Panneau } from "../panneau";
import type { ModuleVue } from "../types";

export interface CelluleCompo {
  /** Colonne de la façade, à partir de 0. */
  colonne: number;
  modules: ModuleVue[];
  /** Rangée de petits modules d'une lettre : toute la largeur. */
  lettres: boolean;
}

export interface GrilleCompo {
  colonnes: number;
  /** Une entrée par ligne du tableau, cellules de gauche à droite. */
  lignes: CelluleCompo[][];
}

/** Largeur à partir de laquelle un module ouvre une colonne (mm). */
const GRAND_MM = 450;
/** Deux modules presque alignés sont dans la même colonne (mm). */
const ALIGNE_MM = 25;

export function grilleCompo(p: Panneau): GrilleCompo {
  const departs: number[] = [0];
  for (const x of p.modules.filter((m) => m.largeur_mm >= GRAND_MM).map((m) => m.x_mm).sort((a, b) => a - b)) {
    if (x - (departs[departs.length - 1] ?? 0) > ALIGNE_MM) departs.push(x);
  }
  const colonne = (m: ModuleVue) => {
    let c = 0;
    departs.forEach((d, i) => {
      if (m.x_mm + ALIGNE_MM >= d) c = i;
    });
    return c;
  };
  const lignes: CelluleCompo[][] = [];
  for (const n of [...new Set(p.modules.map((m) => m.ligne))].sort((a, b) => a - b)) {
    const modules = p.modules.filter((m) => m.ligne === n).sort((a, b) => a.x_mm - b.x_mm);
    const lettres = modules.filter((m) => m.largeur_mm < m.hauteur_mm);
    const cellules: CelluleCompo[] = [];
    for (const m of modules.filter((x) => !lettres.includes(x))) {
      const c = colonne(m);
      const derniere = cellules[cellules.length - 1];
      if (derniere?.colonne === c) derniere.modules.push(m);
      else cellules.push({ colonne: c, modules: [m], lettres: false });
    }
    if (cellules.length) lignes.push(cellules);
    if (lettres.length) lignes.push([{ colonne: 0, modules: lettres, lettres: true }]);
  }
  return { colonnes: departs.length, lignes };
}
