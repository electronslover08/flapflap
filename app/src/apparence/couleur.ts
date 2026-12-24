// Calculs de couleur : sRGB <-> OKLCH (Björn Ottosson, repris par CSS Color 4),
// contraste WCAG 2.x, ajustements qui gardent la teinte.
//
// Pourquoi OKLCH pour les couleurs dérivées (survol, appui, texte sur accent,
// accent lisible) : sa luminosité L est perceptuellement régulière quelle que
// soit la teinte (en HSL, un jaune et un bleu de même « L » n'ont pas du tout la
// même clarté perçue) et la teinte h reste stable quand on éclaircit ou fonce
// (CIELCh dérive vers le violet dans les bleus). On ne change que L, et C si la
// couleur sort du gamut sRGB.

export type Rvb = [number, number, number]; // 0..1, sRGB encodé
export interface Oklch {
  l: number; // 0..1
  c: number; // ≥ 0
  h: number; // degrés
}

export const NOIR = "#000000";
export const BLANC = "#ffffff";

/** « #RRGGBB » (6 chiffres hexadécimaux, majuscules ou minuscules). */
export const HEX = /^#[0-9a-fA-F]{6}$/;

export function estHex(s: unknown): s is string {
  return typeof s === "string" && HEX.test(s);
}

export function hexVersRvb(hex: string): Rvb {
  if (!estHex(hex)) throw new Error(`couleur invalide : ${hex}`);
  return [1, 3, 5].map((i) => Number.parseInt(hex.slice(i, i + 2), 16) / 255) as Rvb;
}

export function rvbVersHex(c: Rvb): string {
  return `#${c.map((x) => Math.round(Math.min(1, Math.max(0, x)) * 255).toString(16).padStart(2, "0")).join("")}`;
}

const lineaire = (x: number) => (x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4);
const encode = (x: number) => (x <= 0.0031308 ? 12.92 * x : 1.055 * x ** (1 / 2.4) - 0.055);

/** Luminance relative WCAG 2.x. */
export function luminance(hex: string): number {
  const [r, v, b] = hexVersRvb(hex).map(lineaire) as Rvb;
  return 0.2126 * r + 0.7152 * v + 0.0722 * b;
}

/** Rapport de contraste WCAG 2.x (1 à 21). */
export function contraste(a: string, b: string): number {
  const [x, y] = [luminance(a), luminance(b)].sort((p, q) => q - p) as [number, number];
  return (x + 0.05) / (y + 0.05);
}

/** Contraste arrondi vers le bas à 2 décimales (jamais « 4,50 » pour 4,499). */
export function contrasteAffiche(a: string, b: string): number {
  return Math.floor(contraste(a, b) * 100) / 100;
}

export function rvbVersOklch(c: Rvb): Oklch {
  const [r, g, b] = c.map(lineaire) as Rvb;
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  const L = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
  const A = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
  const B = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
  const C = Math.hypot(A, B);
  let h = (Math.atan2(B, A) * 180) / Math.PI;
  if (h < 0) h += 360;
  return { l: L, c: C, h: C < 1e-6 ? 0 : h };
}

/** OKLCH -> sRGB linéaire non borné (peut sortir de [0, 1]). */
function oklchVersLineaire({ l: L, c: C, h }: Oklch): Rvb {
  const a = C * Math.cos((h * Math.PI) / 180);
  const b = C * Math.sin((h * Math.PI) / 180);
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
  ];
}

const dansGamut = (c: Rvb) => c.every((x) => x >= -1e-6 && x <= 1 + 1e-6);

/** OKLCH -> sRGB ; hors gamut, la chroma est réduite (L et h gardés). */
export function oklchVersRvb(o: Oklch): Rvb {
  let col = oklchVersLineaire(o);
  if (!dansGamut(col)) {
    let [bas, haut] = [0, o.c];
    for (let i = 0; i < 24; i++) {
      const mi = (bas + haut) / 2;
      if (dansGamut(oklchVersLineaire({ ...o, c: mi }))) bas = mi;
      else haut = mi;
    }
    col = oklchVersLineaire({ ...o, c: bas });
  }
  return col.map((x) => encode(Math.min(1, Math.max(0, x)))) as Rvb;
}

export function hexVersOklch(hex: string): Oklch {
  return rvbVersOklch(hexVersRvb(hex));
}

export function oklchVersHex(o: Oklch): string {
  return rvbVersHex(oklchVersRvb(o));
}

/** Même teinte et chroma, luminosité OKLCH décalée de `delta` (bornée 0..1). */
export function decaler(hex: string, delta: number): string {
  const o = hexVersOklch(hex);
  return oklchVersHex({ ...o, l: Math.min(1, Math.max(0, o.l + delta)) });
}

/**
 * Couleur la plus proche de `hex` (même teinte, luminosité OKLCH changée le
 * moins possible) dont le contraste avec `fond` atteint `minimum`. Renvoie
 * `hex` inchangé s'il passe déjà, null si aucune luminosité ne suffit.
 */
export function corrigerContraste(hex: string, fond: string, minimum: number): string | null {
  if (contraste(hex, fond) >= minimum) return hex;
  const o = hexVersOklch(hex);
  const candidats: string[] = [];
  for (const sens of [-1, 1]) {
    // la luminosité limite : on cherche le plus petit écart qui passe
    let [bas, haut] = [0, sens < 0 ? o.l : 1 - o.l];
    const essai = (d: number) => oklchVersHex({ ...o, l: Math.min(1, Math.max(0, o.l + sens * d)) });
    if (contraste(essai(haut), fond) < minimum) continue;
    for (let i = 0; i < 30; i++) {
      const mi = (bas + haut) / 2;
      if (contraste(essai(mi), fond) >= minimum) haut = mi;
      else bas = mi;
    }
    candidats.push(essai(haut));
  }
  if (!candidats.length) return null;
  const ecart = (x: string) => Math.abs(hexVersOklch(x).l - o.l);
  return candidats.sort((a, b) => ecart(a) - ecart(b))[0] ?? null;
}

/** Noir ou blanc, celui qui contraste le plus avec `fond`. */
export function noirOuBlanc(fond: string): string {
  return contraste(NOIR, fond) >= contraste(BLANC, fond) ? NOIR : BLANC;
}

/** Mélange linéaire en sRGB encodé (comme color-mix(in srgb)) : t = part de `a`. */
export function melanger(a: string, b: string, t: number): string {
  const x = hexVersRvb(a);
  const y = hexVersRvb(b);
  return rvbVersHex(x.map((v, i) => v * t + (y[i] ?? 0) * (1 - t)) as Rvb);
}
