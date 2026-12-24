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

import { ajuster, police, type Mesureur } from "./ajuster";
import { CHAMPS, POSITION_ABSENTE, rendu, tables, type Cle } from "../tables";

export type Ordre =
  | { type: "rect"; x: number; y: number; w: number; h: number; fond: string; trait?: string; epaisseur?: number; hachure?: boolean }
  | { type: "ligne"; x1: number; y1: number; x2: number; y2: number; couleur: string; epaisseur: number }
  | { type: "texte"; x: number; y: number; texte: string; couleur: string; police: string; aligne: "center" | "left"; haut?: boolean }
  | { type: "ovale"; cx: number; cy: number; rx: number; ry: number; couleur: string; plein: boolean };

const C = tables.couleurs;
/** Pli horizontal d'une palette. */
const PLI = "#11131f";
/** Module hors service (@). */
const ABSENT_FOND = "#3a3a3a";
const ABSENT_TEXTE = "#d0d0d0";
/** Cartouche « Lyria ». */
const CARTOUCHE = "#8a8d93";
/** Boîtier de l'aperçu (fia_gui.py, ApercuTableau). */
const BOITIER = "#0d0e11";
const BOITIER_BORD = "#3a3d45";
const BANDE_FIXE = "#25272e";
const PLAQUE = "#f4f4f4";
const PLAQUE_BORD = "#9aa0b5";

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
  cle: Cle,
  pos: number | null,
): Ordre[] {
  if (pos === POSITION_ABSENTE) {
    // module mis hors service
    const a = ajuster(m, "@", w - 8, h, Math.max(7, ent(h * 0.5)), true);
    return [
      { type: "rect", x, y, w, h, fond: ABSENT_FOND, trait: C.noir, hachure: true },
      { type: "texte", x: x + w / 2, y: y + h / 2, texte: a.texte, couleur: ABSENT_TEXTE, police: a.police, aligne: "center" },
    ];
  }
  const st = rendu(cle, pos);
  const txt = st?.texte ?? "";
  const vide = !txt && !st?.zone_gauche;
  const ordres: Ordre[] = [
    { type: "rect", x, y, w, h, fond: vide || !st ? C.bleu_cff : st.fond, trait: C.noir },
    { type: "ligne", x1: x, y1: y + h / 2, x2: x + w, y2: y + h / 2, couleur: PLI, epaisseur: 1 },
  ];
  if (vide || !st) return ordres;
  let gauche = x + 4;
  let droite = x + w - 4;
  if (st.zone_gauche) {
    // « R » noir sur blanc
    const zw = h * 0.95;
    ordres.push({ type: "rect", x: x + 3, y: y + 3, w: zw - 3, h: h - 6, fond: C.blanc });
    ordres.push({
      type: "texte", x: x + zw / 2 + 1, y: y + h / 2, texte: st.zone_gauche, couleur: C.noir,
      police: police(Math.max(7, ent(h * 0.5)), false), aligne: "center",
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
  const dispo = Math.max(10, droite - gauche - 6);
  // taille maximale ; la mesure réelle (ajuster) garantit que le texte tient
  const tailleMax = Math.max(7, ent(h * (st.italique ? 0.56 : 0.46)));
  const a = ajuster(m, txt, dispo, h, tailleMax, st.italique);
  if (cle === "heure" || cle === "minute") {
    ordres.push({ type: "texte", x: (gauche + droite) / 2, y: y + h / 2, texte: a.texte, couleur: st.couleur_texte, police: a.police, aligne: "center" });
  } else {
    // textes et logos alignés à gauche, comme sur la liste de sérigraphie
    ordres.push({ type: "texte", x: gauche + 4, y: y + h / 2, texte: a.texte, couleur: st.couleur_texte, police: a.police, aligne: "left" });
  }
  return ordres;
}

// ---------------------------------------------------------------- tableau
const D = tables.disposition;
/** Dimensions du boîtier (mm) : zone de la plaque, deux colonnes de modules, marges. */
export const LARGEUR_MM = D.zone_gauche_mm + D.x_droite + D.largeur_738 + 40;
export const HAUTEUR_MM = 3 * D.haut_module_mm + 2 * D.ecart_mm + 40;
/** Rapport largeur / hauteur du boîtier (≈ 4,05). */
export const RAPPORT = LARGEUR_MM / HAUTEUR_MM;
const MARGE = 1;

/** Une face du tableau P5v(3), boîtier centré dans la zone, fond transparent
 *  (positions dans l'ordre des modules ; null : inconnue). */
export function planTableau(
  m: Mesureur,
  largeur: number,
  hauteur: number,
  positions: readonly (number | null)[] | null,
): Ordre[] {
  const w = Math.max(largeur, 40);
  const h = Math.max(hauteur, 10);
  const s = Math.min((w - 2 * MARGE) / LARGEUR_MM, (h - 2 * MARGE) / HAUTEUR_MM);
  const x0 = (w - LARGEUR_MM * s) / 2;
  const y0 = (h - HAUTEUR_MM * s) / 2;
  const ordres: Ordre[] = [
    { type: "rect", x: x0, y: y0, w: LARGEUR_MM * s, h: HAUTEUR_MM * s, fond: BOITIER, trait: BOITIER_BORD, epaisseur: 2 },
  ];
  // plaque du numéro de voie (zone gauche)
  const cx = x0 + (20 + D.zone_gauche_mm / 2) * s;
  const cy = y0 + (HAUTEUR_MM * s) / 2;
  const demi = (D.plaque_mm * s) / 2;
  ordres.push({ type: "rect", x: cx - demi, y: cy - demi, w: 2 * demi, h: 2 * demi, fond: PLAQUE, trait: PLAQUE_BORD, epaisseur: 2 });
  ordres.push({
    type: "texte", x: cx, y: cy, texte: D.numero_voie, couleur: C.noir,
    police: police(Math.max(8, ent(D.plaque_mm * s * 0.55)), false), aligne: "center",
  });
  // séparation zone gauche / modules
  const xs = x0 + (20 + D.zone_gauche_mm) * s;
  ordres.push({ type: "ligne", x1: xs, y1: y0 + 8 * s, x2: xs, y2: y0 + (HAUTEUR_MM - 8) * s, couleur: BOITIER_BORD, epaisseur: 2 });
  const xm = xs + 10 * s; // origine de la zone des modules
  const ym = y0 + 20 * s;
  // bande fixe entre minute et retard (ligne 1)
  const [a, b] = D.cache_ligne1;
  ordres.push({ type: "rect", x: xm + a * s, y: ym, w: (b - a) * s, h: D.haut_module_mm * s, fond: BANDE_FIXE });
  CHAMPS.forEach((c, i) => {
    const [ligne, x, l] = D.modules[c.cle];
    const gx = xm + x * s;
    const gy = ym + ligne * (D.haut_module_mm + D.ecart_mm) * s;
    const pos = positions ? (positions[i] ?? null) : null;
    ordres.push(...planPalette(m, gx, gy, l * s, D.haut_module_mm * s, c.cle, pos));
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
