// Moteur de thèmes (lot 2). Une seule source pour les jetons et les jeux :
// app/apparence/ (lue aussi par le Rust). Le mode (Système / Clair / Sombre)
// vient de reglages.json (clé `theme`, partagée avec Python) ; les préférences
// choisissent un jeu pour le clair et un pour le sombre, l'accent, la taille du
// texte, la densité, les animations, les bordures renforcées.
//
// Mode simple : jeu + accent ; les jetons qui dépendent de l'accent (survol,
// appui, texte sur accent, accent lisible comme texte, sélection, barre de
// titre) sont calculés en OKLCH (voir couleur.ts) et toujours ramenés aux
// contrastes minimaux. Mode avancé : jeux personnalisés, chaque jeton modifiable.
//
// Rien ici ne touche au rendu des palettes (palettes/rendu.ts) : il ne lit
// aucune variable CSS.

import jetonsDef from "../../apparence/jetons.json";
import { BLANC, NOIR, contraste, contrasteAffiche, corrigerContraste, estHex, melanger } from "./couleur";

export type Mode = "clair" | "sombre";

export interface Jeu {
  format: "flapflap-jeu";
  version: number;
  id: string;
  nom?: string;
  mode: Mode;
  barre: "systeme" | "jeu";
  ombre_opacite: number;
  couleurs: Record<string, string>;
}

export interface AccentSysteme {
  accent: string;
  clair: string;
  sombre: string;
}

export interface Apparence {
  jeu_clair: string;
  jeu_sombre: string;
  /** « jeu », « systeme » ou « #RRGGBB ». */
  accent: string;
  accent_barre_titre: boolean;
  densite: "normale" | "compacte";
  taille_texte: number;
  animations: boolean;
  contraste_bordures: boolean;
  jeux_perso: Jeu[];
}

export interface BarreTitre {
  fond: string;
  texte: string;
  bordure: string;
}

export interface Paire {
  avant: string;
  fond: string;
  minimum: number;
}

export const NOMS_JETONS: readonly string[] = jetonsDef.jetons.map((j) => j.nom);
export const GROUPES: readonly string[] = jetonsDef.groupes;
export const GROUPE_DE: Readonly<Record<string, string>> = Object.fromEntries(jetonsDef.jetons.map((j) => [j.nom, j.groupe]));
export const CONTRASTES: readonly Paire[] = jetonsDef.contrastes;

const FICHIERS = import.meta.glob<Jeu>("../../apparence/jeux/*.json", { eager: true, import: "default" });
const ORDRE = ["windows-clair", "windows-sombre", "contraste-eleve", "dracula"];
export const JEUX_FOURNIS: readonly Jeu[] = Object.values(FICHIERS).sort((a, b) => ORDRE.indexOf(a.id) - ORDRE.indexOf(b.id));

/** Teintes proposées pour l'accent (palette d'accents de Windows, jetons.json). */
export const TEINTES: readonly string[] = jetonsDef.teintes;

export function jeuFourni(id: string): Jeu | undefined {
  return JEUX_FOURNIS.find((j) => j.id === id);
}

/** Jeu d'un mode : personnalisé ou fourni, repli sur le jeu Windows du mode. */
export function jeuParId(id: string, perso: readonly Jeu[], mode: Mode): Jeu {
  const j = perso.find((x) => x.id === id) ?? jeuFourni(id) ?? jeuFourni(mode === "clair" ? "windows-clair" : "windows-sombre");
  if (!j) throw new Error("jeux Windows absents");
  return j;
}

/** Validation d'un jeu (avant l'envoi au Rust, qui valide de nouveau). */
export function validerJeu(v: unknown): string[] {
  const e: string[] = [];
  if (!v || typeof v !== "object" || Array.isArray(v)) return ["theme.erreur.objet"];
  const j = v as Record<string, unknown>;
  if (j.format !== "flapflap-jeu") e.push("theme.erreur.format");
  if (j.version !== 1) e.push(typeof j.version === "number" && j.version > 1 ? "theme.erreur.version_future" : "theme.erreur.version");
  if (typeof j.id !== "string" || !/^[a-z0-9-]{1,40}$/.test(j.id)) e.push("theme.erreur.id");
  if (j.nom !== undefined && (typeof j.nom !== "string" || !j.nom.trim() || [...j.nom].length > 40 || /\p{Cc}/u.test(j.nom))) e.push("theme.erreur.nom");
  if (j.mode !== "clair" && j.mode !== "sombre") e.push("theme.erreur.mode");
  if (j.barre !== "systeme" && j.barre !== "jeu") e.push("theme.erreur.barre");
  if (typeof j.ombre_opacite !== "number" || j.ombre_opacite < 0 || j.ombre_opacite > 1) e.push("theme.erreur.ombre");
  const c = j.couleurs;
  if (!c || typeof c !== "object") return [...e, "theme.erreur.couleurs"];
  const couleurs = c as Record<string, unknown>;
  for (const n of NOMS_JETONS) if (!estHex(couleurs[n])) e.push(n in couleurs ? "theme.erreur.couleur" : "theme.erreur.jeton_manquant");
  for (const n of Object.keys(couleurs)) if (!NOMS_JETONS.includes(n)) e.push("theme.erreur.jeton_inconnu");
  return e;
}

/** Les trois couleurs dérivées d'un fond plein qui garde un texte lisible. */
function lisible(c: string, sur: string): string {
  return corrigerContraste(c, sur, 4.5) ?? c;
}

/**
 * Jetons qui dépendent de l'accent, calculés depuis une couleur de base :
 * - texte sur accent : blanc en clair, noir en sombre (comme WinUI) ;
 * - accent plein : luminosité OKLCH ajustée (même teinte) pour un contraste
 *   de 5:1 avec ce texte en clair, 8:1 en sombre (accent pâle des thèmes
 *   sombres Windows), afin que survol et appui restent au-dessus de 4,5:1 ;
 * - survol, appui : accent à 90 % et 80 % sur le fond (opacités de WinUI),
 *   ramenés à 4,5:1 si besoin ;
 * - accent en texte : accent ramené à 4,5:1 sur surface, fond, barre, calque.
 */
export function deriverAccent(base: string, mode: Mode, c: Readonly<Record<string, string>>): Record<string, string> {
  const sur = mode === "clair" ? BLANC : NOIR;
  const accent = corrigerContraste(base, sur, mode === "clair" ? 5 : 8) ?? base;
  let texte = accent;
  for (const f of ["surface", "fond", "fond-barre", "calque"]) texte = corrigerContraste(texte, c[f] ?? BLANC, 4.5) ?? texte;
  return {
    accent,
    "accent-survol": lisible(melanger(accent, c.fond ?? sur, 0.9), sur),
    "accent-appui": lisible(melanger(accent, c.fond ?? sur, 0.8), sur),
    "sur-accent": sur,
    "accent-texte": texte,
    "selection-fond": accent,
    "selection-texte": sur,
  };
}

export interface Calcul {
  jeu: Jeu;
  mode: Mode;
  couleurs: Record<string, string>;
  /** Barre de titre aux couleurs du jeu ou de l'accent ; null : celle de Windows. */
  barre: BarreTitre | null;
}

/** Couleurs finales d'un mode, d'après l'apparence choisie. */
export function calculer(a: Apparence, mode: Mode, accentSysteme: AccentSysteme | null, contrasteWindows = false): Calcul {
  const jeu = jeuParId(mode === "clair" ? a.jeu_clair : a.jeu_sombre, a.jeux_perso, mode);
  const couleurs = { ...jeu.couleurs };
  const base = a.accent === "systeme" ? (accentSysteme ? (mode === "clair" ? accentSysteme.clair : accentSysteme.sombre) : null) : estHex(a.accent) ? a.accent : null;
  if (base) Object.assign(couleurs, deriverAccent(base, mode, couleurs));
  if (a.contraste_bordures) {
    couleurs.bordure = couleurs["bordure-controle"] ?? couleurs.bordure ?? "";
    couleurs.separateur = couleurs["bordure-controle"] ?? couleurs.separateur ?? "";
  }
  let barre: BarreTitre | null = null;
  if (a.accent_barre_titre) {
    const accent = couleurs.accent ?? "";
    barre = { fond: accent, texte: couleurs["sur-accent"] ?? "", bordure: accent };
    couleurs["titre-fond"] = barre.fond;
    couleurs["titre-texte"] = barre.texte;
    couleurs["titre-bordure"] = barre.bordure;
  } else if (jeu.barre === "jeu") {
    barre = { fond: couleurs["titre-fond"] ?? "", texte: couleurs["titre-texte"] ?? "", bordure: couleurs["titre-bordure"] ?? "" };
  }
  // thème de contraste de Windows actif : ses couleurs système partout
  if (contrasteWindows) barre = null;
  return { jeu, mode, couleurs, barre };
}

export interface Echec extends Paire {
  mesure: number;
  /** Couleur la plus proche (même teinte) qui passe, ou null. */
  correction: string | null;
}

/** Paires sous leur minimum (rapport mesuré et correction proposée). */
export function echecsContraste(c: Readonly<Record<string, string>>): Echec[] {
  const sortie: Echec[] = [];
  for (const p of CONTRASTES) {
    const a = c[p.avant];
    const f = c[p.fond];
    if (!a || !f) continue;
    if (contraste(a, f) < p.minimum) sortie.push({ ...p, mesure: contrasteAffiche(a, f), correction: corrigerContraste(a, f, p.minimum) });
  }
  return sortie;
}

let echelleCourante = 1;

/** Facteur de la taille du texte (1 = 100 %). Les palettes des sélecteurs le suivent. */
export function echelle(): number {
  return echelleCourante;
}

/** Pose les jetons sur :root (variables CSS) : aucune feuille ne contient de couleur. */
export function appliquer(calcul: Calcul, a: Apparence, sansAnimation = false): void {
  const racine = document.documentElement;
  for (const [nom, valeur] of Object.entries(calcul.couleurs)) racine.style.setProperty(`--c-${nom}`, valeur);
  racine.style.setProperty("--o-ombre", `${Math.round(calcul.jeu.ombre_opacite * 100)}%`);
  echelleCourante = a.taille_texte / 100;
  racine.style.setProperty("--echelle", String(echelleCourante));
  racine.style.setProperty("--densite", a.densite === "compacte" ? "0.75" : "1");
  racine.style.setProperty("--compact", a.densite === "compacte" ? "1" : "0");
  racine.style.setProperty("color-scheme", calcul.mode === "sombre" ? "dark" : "light");
  racine.toggleAttribute("data-sans-animation", sansAnimation || !a.animations);
}
