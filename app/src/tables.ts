// Tables du tableau de Sierre : app/tables/flapflap.json, généré par
// outils/exporter_tables.py depuis les fichiers Python (une seule source,
// aussi lue par le Rust). Aucune table n'est recopiée ici.

import donnees from "../tables/flapflap.json";
import { t, texte } from "./i18n";

export type Cle = "heure" | "minute" | "retard" | "categorie" | "via1" | "remarque" | "via2" | "destination";

/** Rendu d'une position : résultat de style_palette + texte_palette (fia_gui.py). */
export interface PaletteRendu {
  position: number;
  texte: string;
  fond: string;
  couleur_texte: string;
  italique: boolean;
  oeil: boolean;
  zone_gauche: string | null;
  cartouche: string | null;
}

/** Ligne de la liste déroulante d'un champ (entrees_champ). */
export interface Entree {
  position: number;
  legende: string;
  recherche: string;
}

export interface Champ {
  cle: Cle;
  libelle: string;
  positions: number;
  textes: Record<string, string>;
}

interface Tables {
  position_absente: number;
  oeil: string;
  champs: Champ[];
  palettes: Record<Cle, PaletteRendu[]>;
  entrees: Record<Cle, Entree[]>;
  /** Positions qui ne sont plus valables (toujours dans les modules). */
  obsoletes: Record<Cle, number[]>;
  config_r4_attendue: string;
  couleurs: {
    bleu_cff: string;
    rouge_cff: string;
    jaune: string;
    blanc: string;
    noir: string;
    cadre: string;
    vide_palette: string;
    jaune_etiquette: string;
  };
  disposition: {
    modules: Record<Cle, [number, number, number]>;
    cache_ligne1: [number, number];
    largeur_738: number;
    x_droite: number;
    zone_gauche_mm: number;
    numero_voie: string;
    /** Mot écrit sur la plaque de Sierre. */
    mot_voie: string;
    /** Plaque du numéro de voie (mm), depuis le coin haut gauche du cadre
     *  (fia_gui.py, PLAQUE_MM). */
    plaque_mm: {
      cote: number;
      trait: number;
      rayon: number;
      /** Haut du cadre, sous le haut de la première rangée. */
      sous_module: number;
      mot_corps: number;
      mot_x: number;
      mot_base: number;
      numero_corps: number;
      numero_base: number;
      numero_large: number;
    };
    haut_module_mm: number;
    ecart_mm: number;
    haut_palette_bouton: number;
    haut_palette_liste: number;
    haut_ligne_liste: number;
    lignes_liste_max: number;
  };
  palinc: {
    nb_positions: string[];
    type_par_positions: Record<string, number>;
    limites_pulses: Record<string, [number, number]>;
    courant_repos: string;
    courant_rotation: { petit: string; grand: string };
    champs_protocole: [string, string][];
    remarques_protocole: string[];
    entete_protocole: string;
    grands_sierre: string[];
  };
  constantes: {
    adresse_defaut: number;
    delai_verif_s: number;
    delai_verif_min_s: number;
    delai_verif_max_s: number;
    delai_sauvegarde_ms: number;
    version_reglages: number;
    /** Maintien (carte des valeurs vérifiées, C14) : lecture seule. */
    intervalle_renvoi_s: number;
    intervalle_maintien_s: number;
    essais_question: number;
  };
  textes: {
    cibles: { tableau: string; modules: string };
    profils: { tableau: [string, string]; modules: [string, string] };
    vues: { affichage: string; modules: string };
    liaisons: { envoi_seul: string; relecture: string };
    themes: Record<string, string>;
    aide: Record<"affichage" | "modules", { titre: string; texte: string }>;
    rappel_interrupteur: string;
    rappel_modules: string;
  };
}

export const tables = donnees as unknown as Tables;

export const POSITION_ABSENTE = tables.position_absente;
export const CHAMPS: readonly Champ[] = tables.champs;

export function champ(cle: Cle): Champ {
  const c = CHAMPS.find((x) => x.cle === cle);
  if (!c) throw new Error(`champ inconnu : ${cle}`);
  return c;
}

/** Position neutre (sans texte) : la dernière palette. */
export function neutre(cle: Cle): number {
  return champ(cle).positions - 1;
}

/** Texte d'une position, comme texte_position (fia_flapflap.py). Le texte
 *  imprimé sur la palette n'est jamais traduit ; seuls les cas spéciaux le sont. */
export function textePosition(cle: Cle, pos: number): string {
  if (pos === POSITION_ABSENTE) return t("palette.absent");
  if (pos === neutre(cle)) return t("palette.neutre");
  return champ(cle).textes[String(pos)] ?? t("palette.vide");
}

/** Libellé d'un module dans la langue de l'interface (les tables gardent le
 *  libellé français de l'interface Python). */
export function libelle(cle: Cle): string {
  return texte(`module.${cle}`);
}

/** Légende d'une entrée de liste : « neutre », « @ » ou « #n ». */
export function legende(e: Entree): string {
  if (e.legende === "neutre") return t("palette.legende_neutre");
  return e.legende;
}

/** Rendu de la position (null : position inconnue, palette vide). */
export function rendu(cle: Cle, pos: number | null): PaletteRendu | null {
  if (pos === null || pos < 0) return null;
  return tables.palettes[cle][pos] ?? null;
}

/** Position d'une minute (0-59) d'après les textes du rouleau (« 05 »). */
export function positionMinute(minute: number): number {
  const texte = String(minute).padStart(2, "0");
  const t = Object.entries(champ("minute").textes).find(([, v]) => v === texte);
  if (!t) throw new Error(`minute ${minute} absente du rouleau`);
  return Number(t[0]);
}

/** Largeur d'une palette aux proportions réelles du module (140 mm de haut). */
export function largeurPalette(cle: Cle, hauteur: number): number {
  return Math.round((hauteur * tables.disposition.modules[cle][2]) / tables.disposition.haut_module_mm);
}
