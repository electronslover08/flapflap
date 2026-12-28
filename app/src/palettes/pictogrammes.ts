// Pictogrammes imprimés sur les palettes. Le fichier d'un tableau les écrit
// entre crochets, au milieu du texte : « Gare [avion] ». Ici, un pictogramme
// simple et sans marque est dessiné avec une icône locale ; un autre signe (un
// logo) montre son mot, sans crochets et en petit : ce n'est pas un texte
// imprimé, et aucun logo n'est imité.
//
// Seul le dessin change. Le nom lu par un lecteur d'écran et la recherche
// gardent le mot. Un texte sans crochets ne passe jamais par ici.

import { trace, type Icone } from "../icones/icones";
import { ajuster, type Mesureur } from "./ajuster";
import type { Ordre } from "./rendu";

/** Signes dessinés ; `etages` : la même icône deux fois, l'une sur l'autre. */
const PICTOS: Readonly<Record<string, { icone: Icone; etages?: true }>> = {
  avion: { icone: "airplane_filled" },
  autobus: { icone: "vehicle_bus_filled" },
  restaurant: { icone: "food_filled" },
  voiture: { icone: "vehicle_car_filled" },
  "voiture-lits": { icone: "bed_filled" },
  // deux lits superposés : une palette peut porter les deux signes
  couchettes: { icone: "bed_filled", etages: true },
};

const ENTRE_CROCHETS = /\[([^[\]]+)\]/g;
/** Premier caractère à usage privé d'Unicode : un signe compte pour une lettre. */
const PRIVE = 0xe000;
const SIGNE = /([\ue000-\uf8ff])/;

/** Côté de l'icône et place qu'elle prend sur la ligne, en em (l'icône a une
 *  marge de 2 sur 20 de chaque côté). */
const COTE = 1.3;
const AVANCE = 1.17;
/** Taille d'un mot qui remplace un logo, par rapport au texte. */
const REDUIT = 0.7;
const PX_MIN = 9;

const enPx = (police: string) => Number(/(\d+)px/.exec(police)?.[1] ?? 0);
const reduite = (police: string) => police.replace(/(\d+)px/, (_, n: string) => `${Math.max(PX_MIN, Math.round(Number(n) * REDUIT))}px`);

export function aDesSignes(texte: string): boolean {
  return texte.search(ENTRE_CROCHETS) >= 0;
}

/** Le texte sans ses crochets (recherche). */
export function sansCrochets(texte: string): string {
  return texte.replace(ENTRE_CROCHETS, "$1");
}

export interface PlaceTexte {
  /** Bord gauche du texte, ou milieu s'il est centré. */
  x: number;
  /** Milieu de la palette. */
  y: number;
  largeur: number;
  hauteur: number;
  tailleMax: number;
  italique: boolean;
  couleur: string;
  centre: boolean;
}

/** Ordres de dessin d'un texte qui contient des signes entre crochets. */
export function planAvecSignes(m: Mesureur, texte: string, place: PlaceTexte): Ordre[] {
  const mots: string[] = [];
  const code = texte.replace(ENTRE_CROCHETS, (_, mot: string) => String.fromCharCode(PRIVE + mots.push(mot.trim()) - 1));
  const mot = (morceau: string): string | undefined => mots[morceau.charCodeAt(0) - PRIVE];
  const morceaux = (ligne: string) => ligne.split(SIGNE).filter((x) => x !== "");
  const largeurDe = (x: string, police: string): number => {
    const signe = mot(x);
    if (signe === undefined) return m.largeur(x, police);
    return PICTOS[signe] ? enPx(police) * AVANCE : m.largeur(signe, reduite(police));
  };
  const largeur = (ligne: string, police: string) => morceaux(ligne).reduce((l, x) => l + largeurDe(x, police), 0);

  // même règle de taille et de coupure qu'un texte simple
  const a = ajuster({ largeur, interligne: (p) => m.interligne(p) }, code, place.largeur, place.hauteur, place.tailleMax, place.italique);
  const lignes = a.texte.split("\n");
  const pas = m.interligne(a.police);
  const ordres: Ordre[] = [];
  lignes.forEach((ligne, i) => {
    const y = place.y + (i - (lignes.length - 1) / 2) * pas;
    let x = place.centre ? place.x - largeur(ligne, a.police) / 2 : place.x;
    for (const morceau of morceaux(ligne)) {
      const signe = mot(morceau);
      const picto = signe === undefined ? undefined : PICTOS[signe];
      if (picto) ordres.push(...dessinDuSigne(picto, x, y, enPx(a.police), place.couleur));
      else {
        const police = signe === undefined ? a.police : reduite(a.police);
        ordres.push({ type: "texte", x, y, texte: signe ?? morceau, couleur: place.couleur, police, aligne: "left" });
      }
      x += largeurDe(morceau, a.police);
    }
  });
  return ordres;
}

function dessinDuSigne(p: { icone: Icone; etages?: true }, x: number, y: number, px: number, couleur: string): Ordre[] {
  const milieu = x + (px * AVANCE) / 2;
  const un = (cote: number, cy: number): Ordre => ({ type: "picto", x: milieu - cote / 2, y: cy - cote / 2, cote, trace: trace(p.icone), couleur });
  if (!p.etages) return [un(px * COTE, y)];
  const cote = px * COTE * 0.6;
  return [un(cote, y - cote * 0.39), un(cote, y + cote * 0.39)];
}
