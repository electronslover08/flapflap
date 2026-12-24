// Taille du texte d'une palette : la plus grande police (mesurée) qui le fait
// tenir dans la case, sur une ligne, ou sur deux si elle deviendrait trop
// petite. Portage de PolicesPalette.ajuster (fia_gui.py). Les tailles sont en
// points, comme Tk (1 pt = 96/72 px) ; la mesure est injectée (canvas réel ou
// mesure factice dans les tests).

export interface Mesureur {
  /** Largeur du texte (px) dans la police CSS donnée. */
  largeur(texte: string, police: string): number;
  /** Hauteur d'une ligne (px) dans la police CSS donnée. */
  interligne(police: string): number;
}

/** Police des palettes (Tk « Helvetica » gras = Arial gras sous Windows). */
export function police(taillePt: number, italique: boolean): string {
  const px = Math.round((taillePt * 96) / 72);
  return `${italique ? "italic " : ""}bold ${px}px Arial, Helvetica, sans-serif`;
}

/** Coupe un texte en deux lignes de longueurs aussi proches que possible. */
export function couperEnDeux(texte: string): string {
  const mots = texte.split(/\s+/).filter((m) => m !== "");
  if (mots.length < 2) return texte;
  let meilleur = 1;
  let ecart = Infinity;
  for (let i = 1; i < mots.length; i++) {
    const e = Math.abs(mots.slice(0, i).join(" ").length - mots.slice(i).join(" ").length);
    if (e < ecart) {
      ecart = e;
      meilleur = i;
    }
  }
  return `${mots.slice(0, meilleur).join(" ")}\n${mots.slice(meilleur).join(" ")}`;
}

export interface Ajuste {
  /** Texte, avec « \n » s'il est sur deux lignes. */
  texte: string;
  taille: number;
  police: string;
}

export function ajuster(
  m: Mesureur,
  texte: string,
  largeur: number,
  hauteur: number,
  tailleMax: number,
  italique: boolean,
): Ajuste {
  const plusGrande = (lignes: string[], hmax: number): number => {
    for (let t = Math.max(7, tailleMax); t > 6; t--) {
      const p = police(t, italique);
      const large = Math.max(...lignes.map((l) => m.largeur(l, p)));
      if (large <= largeur && m.interligne(p) * lignes.length <= hmax) return t;
    }
    return 7;
  };
  const t1 = plusGrande([texte], hauteur * 0.9);
  const une: Ajuste = { texte, taille: t1, police: police(t1, italique) };
  if (t1 >= tailleMax * 0.62 || !texte.includes(" ")) return une;
  const deux = couperEnDeux(texte);
  const t2 = plusGrande(deux.split("\n"), hauteur * 0.92);
  // à taille égale (police minimale), deux lignes débordent moins qu'une
  const deborde = m.largeur(texte, police(t1, italique)) > largeur;
  if (t2 > t1 || (t2 === t1 && deborde)) return { texte: deux, taille: t2, police: police(t2, italique) };
  return une;
}
