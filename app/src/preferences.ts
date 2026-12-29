// Préférences de l'application (preferences.json). Une seule source pour les
// clés, types, défauts et sections : app/preferences/schema.json, lu aussi par
// le Rust. Chaque valeur est validée ici avant l'envoi, puis de nouveau par le
// Rust à l'écriture et à la lecture. Les modifications sont enregistrées
// 500 ms après la dernière.

import schema from "../preferences/schema.json";
import { estHex } from "./apparence/couleur";
import { validerJeu } from "./apparence/theme";

export interface DefReglage {
  cle: string;
  section: string;
  type: string;
  valeurs?: (string | number)[];
  min?: number;
  max?: number;
  defaut: unknown;
  /** État mémorisé (position de la fenêtre…), pas un réglage : ni montré, ni
   *  réinitialisé, ni exporté, ni importé. */
  etat?: boolean;
}

export const DEFINITIONS: readonly DefReglage[] = schema.reglages as DefReglage[];
export const SECTIONS: readonly string[] = schema.sections;
export const VERSION = schema.schema_version;

export function definition(cle: string): DefReglage | undefined {
  return DEFINITIONS.find((d) => d.cle === cle);
}

function lire(v: unknown, cle: string): unknown {
  return cle.split(".").reduce<unknown>((acc, k) => (acc && typeof acc === "object" ? (acc as Record<string, unknown>)[k] : undefined), v);
}

function placer(v: Record<string, unknown>, cle: string, valeur: unknown): void {
  const morceaux = cle.split(".");
  let acc = v;
  for (const k of morceaux.slice(0, -1)) {
    const suivant = acc[k];
    if (!suivant || typeof suivant !== "object") acc[k] = {};
    acc = acc[k] as Record<string, unknown>;
  }
  acc[morceaux[morceaux.length - 1] ?? cle] = valeur;
}

/** Valeur acceptable pour sa définition ? (mêmes règles que preferences.rs) */
export function valide(d: DefReglage, v: unknown): boolean {
  switch (d.type) {
    case "booleen":
      return typeof v === "boolean";
    case "choix":
      return (d.valeurs ?? []).includes(v as string | number);
    case "entier":
      return Number.isInteger(v) && (d.min === undefined || (v as number) >= d.min) && (d.max === undefined || (v as number) <= d.max);
    case "texte":
      return typeof v === "string" && (d.max === undefined || [...v].length <= d.max) && !/\p{Cc}/u.test(v);
    case "jeu":
      return typeof v === "string" && /^[a-z0-9-]{1,40}$/.test(v);
    case "accent":
      return v === "jeu" || v === "systeme" || estHex(v);
    case "jeux":
      return Array.isArray(v) && v.length <= (d.max ?? Infinity) && v.every((j) => validerJeu(j).length === 0);
    case "fenetre": {
      if (v === null) return true;
      const o = v as Record<string, unknown>;
      return typeof v === "object" && ["x", "y", "largeur", "hauteur"].every((k) => Number.isInteger(o[k])) && typeof o.agrandie === "boolean";
    }
    // tableau choisi : { id, gare, voie | null, type, textes facultatif }
    case "panneau": {
      const o = objet(v);
      return (
        o !== null &&
        idPanneau(o.id) &&
        texteCourt(o.gare, 60) &&
        texteCourt(o.type, 30) &&
        (o.voie === null || texteCourt(o.voie, 10)) &&
        (o.textes === undefined || typeof o.textes === "boolean")
      );
    }
    // compositions des autres tableaux : { id: { module: position | null } }
    case "compositions": {
      const o = objet(v);
      return o !== null && Object.keys(o).length <= (d.max ?? Infinity) && Object.entries(o).every(([id, c]) => idPanneau(id) && compositionValide(c));
    }
    // palettes changées à la main : { id: { module: { position: obsolète } } }
    case "obsoletes": {
      const o = objet(v);
      return o !== null && Object.keys(o).length <= (d.max ?? Infinity) && Object.entries(o).every(([id, c]) => idPanneau(id) && obsoletesValides(c));
    }
    // mot de la plaque de voie choisi à la main : { gare: mot }, "" : sans mot
    case "mots_voie": {
      const o = objet(v);
      return o !== null && Object.keys(o).length <= (d.max ?? Infinity) && Object.entries(o).every(([gare, mot]) => texteCourt(gare, 60) && (d.valeurs ?? []).includes(mot as string));
    }
    // dispositions acceptées : `cle_ordre` des tableaux
    case "cles_ordre":
      return Array.isArray(v) && v.length <= (d.max ?? Infinity) && v.every(cleOrdre) && new Set(v).size === v.length;
    default:
      return false;
  }
}

function objet(v: unknown): Record<string, unknown> | null {
  return v !== null && typeof v === "object" && !Array.isArray(v) ? (v as Record<string, unknown>) : null;
}

/** Sert de nom de fichier : jamais celui d'un périphérique de Windows. */
function idPanneau(v: unknown): boolean {
  return typeof v === "string" && /^(?!(?:con|prn|aux|nul|com[1-9]|lpt[1-9])$)[a-z0-9-]{1,60}$/.test(v);
}

/** `<identifiant>-<empreinte de la disposition>`, calculée par le Rust. */
function cleOrdre(v: unknown): boolean {
  return typeof v === "string" && /^.+-[0-9a-f]{16}$/.test(v) && idPanneau(v.slice(0, -17));
}

function texteCourt(v: unknown, max: number): boolean {
  return typeof v === "string" && v.trim() !== "" && [...v].length <= max && !/\p{Cc}/u.test(v);
}

/** Positions d'un tableau : -1 (module absent) à 61, ou null ; 40 modules au plus. */
function compositionValide(v: unknown): boolean {
  const c = objet(v);
  return (
    c !== null &&
    Object.keys(c).length <= 40 &&
    Object.entries(c).every(([cle, p]) => /^[a-z0-9_]{1,30}$/.test(cle) && (p === null || (Number.isInteger(p) && (p as number) >= -1 && (p as number) <= 61)))
  );
}

/** Choix d'un tableau : positions de 0 à 60 (la palette bleue n'en a pas). */
function obsoletesValides(v: unknown): boolean {
  const c = objet(v);
  const palettes = (x: unknown): boolean => {
    const p = objet(x);
    return p !== null && Object.entries(p).every(([k, b]) => /^(?:0|[1-9]\d?)$/.test(k) && Number(k) <= 60 && typeof b === "boolean");
  };
  return c !== null && Object.keys(c).length <= 40 && Object.entries(c).every(([cle, x]) => /^[a-z0-9_]{1,30}$/.test(cle) && palettes(x));
}

/** « Tout réinitialiser » : toutes les clés sauf les jeux de couleurs
 *  personnalisés (travail de l'utilisateur, jamais effacé en bloc). */
export function clesAReinitialiser(cles: readonly string[]): string[] {
  return cles.filter((c) => c !== "apparence.jeux_perso" && estReglage(c));
}

/** Réglage de l'utilisateur (et non état mémorisé par l'application). */
export function estReglage(cle: string): boolean {
  return definition(cle)?.etat !== true;
}

export function defauts(): Record<string, unknown> {
  const v: Record<string, unknown> = { schema_version: VERSION };
  for (const d of DEFINITIONS) placer(v, d.cle, structuredClone(d.defaut));
  return v;
}

export class Preferences {
  private valeurs: Record<string, unknown>;
  private minuterie: number | undefined;
  private readonly abonnes = new Set<(cle: string) => void>();
  /** Valeurs reçues mais refusées ici : leur défaut n'est pas un choix, il
   *  n'est jamais envoyé (pour le tableau, ce serait Sierre). */
  private readonly refusees = new Set<string>();

  constructor(
    initiales: unknown,
    private readonly enregistrer: (v: Record<string, unknown>) => Promise<unknown>,
  ) {
    this.valeurs = defauts();
    // préférences déjà validées par le Rust ; on ne garde que les clés connues
    for (const d of DEFINITIONS) {
      const x = lire(initiales, d.cle);
      if (x === undefined) continue;
      if (valide(d, x)) placer(this.valeurs, d.cle, x);
      else this.refusees.add(d.cle);
    }
  }

  get<T>(cle: string): T {
    const x = lire(this.valeurs, cle);
    return (x === undefined ? definition(cle)?.defaut : x) as T;
  }

  /** Change une valeur ; refusée (false) si elle n'est pas valide. */
  set(cle: string, valeur: unknown): boolean {
    const d = definition(cle);
    if (!d || !valide(d, valeur)) return false;
    if (!this.refusees.delete(cle) && JSON.stringify(lire(this.valeurs, cle)) === JSON.stringify(valeur)) return true;
    placer(this.valeurs, cle, structuredClone(valeur));
    for (const f of this.abonnes) f(cle);
    this.planifier();
    return true;
  }

  defaut<T>(cle: string): T {
    return definition(cle)?.defaut as T;
  }

  /** La valeur diffère-t-elle de la valeur par défaut ? */
  modifie(cle: string): boolean {
    return JSON.stringify(this.get(cle)) !== JSON.stringify(this.defaut(cle));
  }

  reinitialiser(cles: readonly string[]): void {
    for (const c of cles) this.set(c, structuredClone(this.defaut(c)));
  }

  cles(section?: string): string[] {
    return DEFINITIONS.filter((d) => !section || d.section === section).map((d) => d.cle);
  }

  abonner(f: (cle: string) => void): () => void {
    this.abonnes.add(f);
    return () => this.abonnes.delete(f);
  }

  /** Copie complète (export, tests). */
  tout(): Record<string, unknown> {
    return structuredClone(this.valeurs);
  }

  private planifier(): void {
    window.clearTimeout(this.minuterie);
    this.minuterie = window.setTimeout(() => void this.maintenant(), 500);
  }

  /** Enregistre tout de suite (fermeture). */
  async maintenant(): Promise<void> {
    window.clearTimeout(this.minuterie);
    this.minuterie = undefined;
    const v = this.tout();
    for (const cle of this.refusees) placer(v, cle, undefined); // absente du JSON : inchangée dans le fichier
    await this.enregistrer(v);
  }
}
