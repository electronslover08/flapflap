// Rendu des palettes et de la face du tableau, d'après la liste de sérigraphie
// 5494 Sierre SER 2017 (page 2 : disposition ; page 3 : couleurs, logos, œil).
// Portage de dessiner_palette et ApercuTableau.dessiner (fia_gui.py).
//
// Un seul module pour l'aperçu, la relecture R2, les boutons des sélecteurs et
// la liste déroulante. Le calcul produit une liste d'ordres de dessin (pur,
// testé sans navigateur) ; `dessiner` les exécute sur un canvas 2D.
// Les couleurs et règles des palettes viennent de tables/flapflap.json ; les
// quelques couleurs du boîtier ci-dessous sont celles de fia_gui.py.
//
// Ce rendu ne dépend d'AUCUN thème, langue ni réglage (contrainte 3) : l'aperçu
// montre l'objet réel. Le fond autour du boîtier est transparent (la page le
// fournit) et les titres sont en HTML (décisions C9, K2) ; le module absent
// est dessiné « @ » seul, neutre en langue (texte explicatif en HTML).
//
// La disposition (modules, lignes, hauteurs, places vides, plaque) et les
// palettes sont celles du tableau donné, par défaut le tableau courant. Une
// palette dont le texte est inconnu montre son numéro (« #12 ») sur un fond
// gris : ce n'est pas un texte imprimé.

import { ajuster, police, type Mesureur } from "./ajuster";
import { aDesSignes, planAvecSignes } from "./pictogrammes";
import { panneau, type Panneau } from "../panneau";
import { POSITION_ABSENTE, tables } from "../tables";

export type Ordre =
  | { type: "rect"; x: number; y: number; w: number; h: number; fond: string; trait?: string; epaisseur?: number; hachure?: boolean }
  | { type: "ligne"; x1: number; y1: number; x2: number; y2: number; couleur: string; epaisseur: number }
  | { type: "texte"; x: number; y: number; texte: string; couleur: string; police: string; aligne: "center" | "left"; haut?: boolean; /** y : ligne de base. */ base?: boolean }
  /** Cadre arrondi, sans fond : dimensions et rayon extérieurs. */
  | { type: "cadre"; x: number; y: number; w: number; h: number; rayon: number; couleur: string; epaisseur: number }
  | { type: "ovale"; cx: number; cy: number; rx: number; ry: number; couleur: string; plein: boolean }
  /** Icône (tracé SVG dans un carré de 20 x 20), coin en haut à gauche. */
  | { type: "picto"; x: number; y: number; cote: number; trace: string; couleur: string };

const C = tables.couleurs;
/** Pli horizontal d'une palette. */
const PLI = "#11131f";
/** Module hors service (@). */
const ABSENT_FOND = "#3a3a3a";
const ABSENT_TEXTE = "#d0d0d0";
/** Palette dont le texte n'est pas connu. */
const INCONNU_FOND = "#4b5164";
const INCONNU_TEXTE = "#e3e6ef";
/** Cartouche « Lyria ». */
const CARTOUCHE = "#8a8d93";
/** Boîtier de l'aperçu (fia_gui.py, ApercuTableau). */
const BOITIER = "#0d0e11";
const BOITIER_BORD = "#3a3d45";
const BANDE_FIXE = "#25272e";

const ent = Math.trunc;

/** Œil stylisé : amande, iris et pupille. */
function oeil(cx: number, cy: number, r: number, couleur: string): Ordre[] {
  return [
    { type: "ovale", cx, cy, rx: 1.6 * r, ry: r, couleur, plein: false },
    { type: "ovale", cx, cy, rx: 0.62 * r, ry: 0.62 * r, couleur, plein: false },
    { type: "ovale", cx, cy, rx: 0.28 * r, ry: 0.28 * r, couleur, plein: true },
  ];
}

/** Ordres de dessin d'une palette (pos null : position inconnue, palette vide). */
export function planPalette(
  m: Mesureur,
  x: number,
  y: number,
  w: number,
  h: number,
  cle: string,
  pos: number | null,
  p: Panneau = panneau(),
): Ordre[] {
  const mod = p.module(cle);
  // palette plus étroite que haute (une lettre) : texte centré, marges réduites
  const lettre = mod.largeur_mm < mod.hauteur_mm;
  const marge = lettre ? 1 : 4;
  if (pos === POSITION_ABSENTE) {
    // module mis hors service
    const a = ajuster(m, "@", w - 8, h, Math.max(7, ent(h * 0.5)), true);
    return [
      { type: "rect", x, y, w, h, fond: ABSENT_FOND, trait: C.noir, hachure: true },
      { type: "texte", x: x + w / 2, y: y + h / 2, texte: a.texte, couleur: ABSENT_TEXTE, police: a.police, aligne: "center" },
    ];
  }
  const st = p.rendu(cle, pos);
  if (st && !st.connue) {
    const a = ajuster(m, `#${st.position}`, w - 2 * marge, h, Math.max(7, ent(h * 0.4)), false);
    return [
      { type: "rect", x, y, w, h, fond: INCONNU_FOND, trait: C.noir },
      { type: "ligne", x1: x, y1: y + h / 2, x2: x + w, y2: y + h / 2, couleur: PLI, epaisseur: 1 },
      { type: "texte", x: x + w / 2, y: y + h / 2, texte: a.texte, couleur: INCONNU_TEXTE, police: a.police, aligne: "center" },
    ];
  }
  const txt = st?.texte ?? "";
  const vide = !txt && !st?.zone_gauche;
  const ordres: Ordre[] = [
    { type: "rect", x, y, w, h, fond: vide || !st ? C.bleu_cff : st.fond, trait: C.noir },
    { type: "ligne", x1: x, y1: y + h / 2, x2: x + w, y2: y + h / 2, couleur: PLI, epaisseur: 1 },
  ];
  if (vide || !st) return ordres;
  let gauche = x + marge;
  let droite = x + w - marge;
  if (st.zone_gauche) {
    // « R » noir sur blanc, ligne S dans sa couleur ; un texte long élargit la zone
    let taille = Math.max(7, ent(h * 0.5));
    const large = m.largeur(st.zone_gauche, police(taille, false)) + h * 0.3;
    const zw = Math.min(Math.max(h * 0.95, large), w - 6);
    while (taille > 7 && m.largeur(st.zone_gauche, police(taille, false)) > zw - 6) taille--;
    ordres.push({ type: "rect", x: x + 3, y: y + 3, w: zw - 3, h: h - 6, fond: st.zone_gauche_fond ?? C.blanc });
    ordres.push({
      type: "texte", x: x + zw / 2 + 1, y: y + h / 2, texte: st.zone_gauche, couleur: st.zone_gauche_texte ?? C.noir,
      police: police(taille, false), aligne: "center",
    });
    gauche = x + zw + 6;
  }
  if (st.oeil) {
    // pictogramme œil à droite
    const zone = h * 1.25;
    const xo = x + w - zone;
    ordres.push({ type: "ligne", x1: xo, y1: y + 3, x2: xo, y2: y + h - 3, couleur: st.couleur_texte, epaisseur: 2 });
    ordres.push(...oeil(xo + zone / 2, y + h / 2, h * 0.32, st.couleur_texte));
    droite = xo - 4;
  }
  if (st.cartouche) {
    // « TGV » + cartouche « Lyria »
    const cw = (droite - gauche) * 0.45;
    ordres.push({ type: "rect", x: droite - cw, y: y + h * 0.18, w: cw, h: h * 0.64, fond: CARTOUCHE });
    ordres.push({
      type: "texte", x: droite - cw / 2, y: y + h / 2, texte: st.cartouche, couleur: C.blanc,
      police: police(Math.max(7, ent(h * 0.36)), true), aligne: "center",
    });
    droite = droite - cw - 6;
  }
  const dispo = Math.max(10, droite - gauche - (lettre ? 0 : 6));
  // taille maximale ; la mesure réelle (ajuster) garantit que le texte tient
  const tailleMax = Math.max(7, ent(h * (st.italique ? 0.56 : 0.46)));
  const centre = mod.fonction === "heure" || mod.fonction === "minute" || lettre;
  if (aDesSignes(txt)) {
    // pictogrammes écrits entre crochets dans le fichier d'un tableau
    ordres.push(...planAvecSignes(m, txt, {
      x: centre ? (gauche + droite) / 2 : gauche + 4, y: y + h / 2, largeur: dispo, hauteur: h, tailleMax,
      italique: st.italique, couleur: st.couleur_texte, centre,
    }));
    return ordres;
  }
  const a = ajuster(m, txt, dispo, h, tailleMax, st.italique);
  if (centre) {
    ordres.push({ type: "texte", x: (gauche + droite) / 2, y: y + h / 2, texte: a.texte, couleur: st.couleur_texte, police: a.police, aligne: "center" });
  } else {
    // textes et logos alignés à gauche, comme sur la liste de sérigraphie
    ordres.push({ type: "texte", x: gauche + 4, y: y + h / 2, texte: a.texte, couleur: st.couleur_texte, police: a.police, aligne: "left" });
  }
  return ordres;
}

// ---------------------------------------------------------------- tableau
const D = tables.disposition;
/** Marge du boîtier autour des modules (mm, les deux côtés). */
const CADRE_MM = 40;

export interface Boitier {
  largeur: number;
  hauteur: number;
  /** Zone de la plaque du numéro de voie (0 : pas de plaque). */
  gauche: number;
}

/** Dimensions du boîtier (mm) : zone de la plaque, modules, marges. */
export function boitier(p: Panneau = panneau()): Boitier {
  const gauche = p.vue.sans_plaque ? 0 : D.zone_gauche_mm;
  return {
    largeur: gauche + Math.max(...p.modules.map((x) => x.x_mm + x.largeur_mm), ...p.vue.places_vides.map((v) => v.x_mm + v.largeur_mm)) + CADRE_MM,
    hauteur: Math.max(...p.modules.map((x) => x.y_mm + x.hauteur_mm)) + CADRE_MM,
    gauche,
  };
}

/** Rapport largeur / hauteur du boîtier (≈ 4,05 à Sierre). */
export function rapport(p: Panneau = panneau()): number {
  const b = boitier(p);
  return b.largeur / b.hauteur;
}
const MARGE = 1;

export interface Zone {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** Place (px) du boîtier et des modules dans une zone de dessin. */
export interface Geometrie {
  boitier: Zone;
  /** px par mm, en hauteur et pour la plaque de voie. */
  s: number;
  /** px par mm, en largeur, pour les modules : plus que `s` si on élargit. */
  sx: number;
  /** Origine de la zone des modules. */
  xm: number;
  ym: number;
  /** Dans l'ordre des modules. */
  modules: Zone[];
}

/** Boîtier centré dans la zone. `elargi` : il prend toute la largeur, seuls les
 *  modules s'élargissent ; hauteurs, plaque et textes gardent leur forme. */
export function geometrie(largeur: number, hauteur: number, p: Panneau = panneau(), elargi = false): Geometrie {
  const b = boitier(p);
  const w = Math.max(largeur, 40);
  const h = Math.max(hauteur, 10);
  const s = Math.min((w - 2 * MARGE) / b.largeur, (h - 2 * MARGE) / b.hauteur);
  const fixe = b.gauche + CADRE_MM; // plaque et bords
  const lb = elargi ? w - 2 * MARGE : b.largeur * s;
  const sx = elargi ? (lb - fixe * s) / (b.largeur - fixe) : s;
  const zone = { x: (w - lb) / 2, y: (h - b.hauteur * s) / 2, w: lb, h: b.hauteur * s };
  // avec une plaque : le bord, la plaque, la séparation, puis les modules
  // (dans cet ordre : au bit près, les nombres de la 0.7.0)
  const xm = b.gauche ? zone.x + (CADRE_MM / 2 + b.gauche) * s + 10 * s : zone.x + (CADRE_MM / 2) * s;
  const ym = zone.y + (CADRE_MM / 2) * s;
  return { boitier: zone, s, sx, xm, ym, modules: p.modules.map((c) => ({ x: xm + c.x_mm * sx, y: ym + c.y_mm * s, w: c.largeur_mm * sx, h: c.hauteur_mm * s })) };
}

/** Zone gauche : fond bleu, cadre blanc arrondi, mot de la gare et numéro de voie.
 *  Mot ou numéro inconnu : sa place reste vide. `s` : px par mm. */
function planPlaque(m: Mesureur, zone: Zone, s: number, mot: string | null, voie: string | null): Ordre[] {
  const P = D.plaque_mm;
  const x = zone.x + (zone.w - P.cote * s) / 2;
  const y = zone.y + P.sous_module * s;
  const gras = (corps: number) => `bold ${(corps * s).toFixed(2)}px Arial, Helvetica, sans-serif`;
  const ordres: Ordre[] = [
    { type: "rect", ...zone, fond: C.bleu_cff },
    { type: "cadre", x, y, w: P.cote * s, h: P.cote * s, rayon: P.rayon * s, couleur: C.blanc, epaisseur: Math.max(1, P.trait * s) },
  ];
  if (mot) ordres.push({ type: "texte", x: x + P.mot_x * s, y: y + P.mot_base * s, texte: mot, couleur: C.blanc, police: gras(P.mot_corps), aligne: "left", base: true });
  if (voie) {
    const corps = P.numero_corps * Math.min(1, (P.numero_large * s) / m.largeur(voie, gras(P.numero_corps)));
    ordres.push({ type: "texte", x: x + (P.cote * s) / 2, y: y + P.numero_base * s, texte: voie, couleur: C.blanc, police: gras(corps), aligne: "center", base: true });
  }
  return ordres;
}

/** Une face du tableau, fond transparent (positions dans l'ordre des modules ;
 *  null : inconnue). */
export function planTableau(
  m: Mesureur,
  largeur: number,
  hauteur: number,
  positions: readonly (number | null)[] | null,
  p: Panneau = panneau(),
  elargi = false,
): Ordre[] {
  const { hauteur: HAUTEUR_MM, gauche } = boitier(p);
  const { boitier: b, s, sx, xm, ym, modules } = geometrie(largeur, hauteur, p, elargi);
  const { x: x0, y: y0 } = b;
  const ordres: Ordre[] = [
    { type: "rect", x: x0, y: y0, w: b.w, h: b.h, fond: BOITIER, trait: BOITIER_BORD, epaisseur: 2 },
  ];
  if (gauche) {
    // plaque du numéro de voie, sur la hauteur des modules
    const zone = { x: x0 + 20 * s, y: ym, w: gauche * s, h: (HAUTEUR_MM - CADRE_MM) * s };
    ordres.push(...planPlaque(m, zone, s, p.vue.mot_voie, p.vue.voie));
    // séparation zone gauche / modules
    const xs = x0 + (20 + gauche) * s;
    ordres.push({ type: "ligne", x1: xs, y1: y0 + 8 * s, x2: xs, y2: y0 + (HAUTEUR_MM - 8) * s, couleur: BOITIER_BORD, epaisseur: 2 });
  }
  // places fermées par une bande fixe (à Sierre, entre minute et retard)
  for (const v of p.vue.places_vides) {
    const ligne = p.modules.filter((x) => x.ligne === v.ligne);
    if (!ligne.length) continue;
    const haut = Math.min(...ligne.map((x) => x.y_mm));
    const bas = Math.max(...ligne.map((x) => x.y_mm + x.hauteur_mm));
    ordres.push({ type: "rect", x: xm + v.x_mm * sx, y: ym + haut * s, w: v.largeur_mm * sx, h: (bas - haut) * s, fond: BANDE_FIXE });
  }
  p.modules.forEach((c, i) => {
    const pos = positions ? (positions[i] ?? null) : null;
    const z = modules[i];
    if (z) ordres.push(...planPalette(m, z.x, z.y, z.w, z.h, c.cle, pos, p));
  });
  return ordres;
}

// ---------------------------------------------------------------- canvas
let motif: CanvasPattern | null = null;

function hachure(ctx: CanvasRenderingContext2D): CanvasPattern | string {
  if (motif) return motif;
  const c = document.createElement("canvas");
  c.width = c.height = 6;
  const g = c.getContext("2d");
  if (!g) return ABSENT_FOND;
  g.strokeStyle = "rgba(255, 255, 255, 0.12)";
  g.beginPath();
  g.moveTo(0, 6);
  g.lineTo(6, 0);
  g.stroke();
  motif = ctx.createPattern(c, "repeat");
  return motif ?? ABSENT_FOND;
}

const chemins = new Map<string, Path2D>();

function chemin(trace: string): Path2D {
  let c = chemins.get(trace);
  if (!c) chemins.set(trace, (c = new Path2D(trace)));
  return c;
}

/** Exécute des ordres de dessin (coordonnées en px CSS). */
export function dessiner(ctx: CanvasRenderingContext2D, ordres: readonly Ordre[]): void {
  for (const o of ordres) {
    switch (o.type) {
      case "rect":
        ctx.fillStyle = o.fond;
        ctx.fillRect(o.x, o.y, o.w, o.h);
        if (o.hachure) {
          ctx.fillStyle = hachure(ctx);
          ctx.fillRect(o.x, o.y, o.w, o.h);
        }
        if (o.trait) {
          ctx.strokeStyle = o.trait;
          ctx.lineWidth = o.epaisseur ?? 1;
          ctx.strokeRect(o.x + 0.5, o.y + 0.5, o.w - 1, o.h - 1);
        }
        break;
      case "cadre": {
        const e = o.epaisseur; // le trait est dessiné à cheval sur son milieu
        ctx.strokeStyle = o.couleur;
        ctx.lineWidth = e;
        ctx.beginPath();
        ctx.roundRect(o.x + e / 2, o.y + e / 2, o.w - e, o.h - e, Math.max(0, o.rayon - e / 2));
        ctx.stroke();
        break;
      }
      case "ligne":
        ctx.strokeStyle = o.couleur;
        ctx.lineWidth = o.epaisseur;
        ctx.beginPath();
        ctx.moveTo(o.x1, o.y1);
        ctx.lineTo(o.x2, o.y2);
        ctx.stroke();
        break;
      case "ovale":
        ctx.beginPath();
        ctx.ellipse(o.cx, o.cy, o.rx, o.ry, 0, 0, 2 * Math.PI);
        if (o.plein) {
          ctx.fillStyle = o.couleur;
          ctx.fill();
        } else {
          ctx.strokeStyle = o.couleur;
          ctx.lineWidth = 2;
          ctx.stroke();
        }
        break;
      case "picto":
        ctx.save();
        ctx.translate(o.x, o.y);
        ctx.scale(o.cote / 20, o.cote / 20);
        ctx.fillStyle = o.couleur;
        ctx.fill(chemin(o.trace));
        ctx.restore();
        break;
      case "texte": {
        ctx.font = o.police;
        ctx.fillStyle = o.couleur;
        ctx.textAlign = o.aligne;
        const lignes = o.texte.split("\n");
        if (o.haut) {
          ctx.textBaseline = "top";
          lignes.forEach((l, i) => ctx.fillText(l, o.x, o.y + i * 16));
          break;
        }
        if (o.base) {
          ctx.textBaseline = "alphabetic";
          ctx.fillText(o.texte, o.x, o.y);
          break;
        }
        // bloc centré verticalement sur y, comme Tk (anchor « w » ou centre)
        ctx.textBaseline = "middle";
        const pas = interligneCanvas(ctx, o.police);
        const debut = o.y - ((lignes.length - 1) * pas) / 2;
        lignes.forEach((l, i) => ctx.fillText(l, o.x, debut + i * pas));
        break;
      }
    }
  }
}

function interligneCanvas(ctx: CanvasRenderingContext2D, p: string): number {
  ctx.font = p;
  const t = ctx.measureText("Hg");
  return t.fontBoundingBoxAscent + t.fontBoundingBoxDescent;
}

/** Mesure réelle du texte (canvas hors écran, mise en cache). */
export function mesureurCanvas(): Mesureur {
  const ctx = document.createElement("canvas").getContext("2d");
  if (!ctx) throw new Error("canvas 2D indisponible");
  const largeurs = new Map<string, number>();
  const interlignes = new Map<string, number>();
  return {
    largeur(texte, p) {
      const k = `${p}|${texte}`;
      let v = largeurs.get(k);
      if (v === undefined) {
        ctx.font = p;
        v = ctx.measureText(texte).width;
        largeurs.set(k, v);
      }
      return v;
    },
    interligne(p) {
      let v = interlignes.get(p);
      if (v === undefined) {
        v = interligneCanvas(ctx, p);
        interlignes.set(p, v);
      }
      return v;
    },
  };
}

/**
 * Prépare un canvas à la taille CSS donnée, net sur un écran à haute densité
 * (backing store x devicePixelRatio), et renvoie son contexte en px CSS.
 */
export function preparerCanvas(canvas: HTMLCanvasElement, largeur: number, hauteur: number): CanvasRenderingContext2D | null {
  const r = window.devicePixelRatio || 1;
  const w = Math.max(1, Math.round(largeur * r));
  const h = Math.max(1, Math.round(hauteur * r));
  if (canvas.width !== w || canvas.height !== h) {
    canvas.width = w;
    canvas.height = h;
  }
  canvas.style.width = `${largeur}px`;
  canvas.style.height = `${hauteur}px`;
  const ctx = canvas.getContext("2d");
  ctx?.setTransform(r, 0, 0, r, 0, 0);
  return ctx;
}
