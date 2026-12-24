// Miroir des structures Rust échangées avec l'interface (noms Rust conservés).

/** `modules` : bus direct (RS485) ; `modules_cotapi` : à travers le contrôleur. */
export type Cible = "tableau" | "modules" | "modules_cotapi";
export type Vue = "affichage" | "modules";
export type Niveau = "info" | "ok" | "alerte" | "erreur" | "octets";
export type Liaison = "envoi_seul" | "relecture";
export type Theme = "system" | "light" | "dark";

export interface EtatService {
  connecte: boolean;
  cible: Cible | null;
  port: string | null;
  occupe: boolean;
  recherche: Cible | null;
  simulateur: boolean;
}

export interface Parametres {
  envoi_seul: boolean;
  maintenir: boolean;
  adresse: number;
}

export interface ParametresConnexion {
  port: string;
  bauds: number;
  format: string;
  cible: Cible;
  rts_emission: boolean;
}

/** Même schéma que l'interface Python (fichier partagé). */
export interface Reglages {
  version: number;
  port: string;
  liaison: Liaison;
  adresse: number;
  delai_verif: number;
  maintenir: boolean;
  theme: Theme;
  journal_ouvert: boolean;
  /** Position par module (null : neutre, -1 : module absent). */
  composition: Record<string, number | null>;
}

/** Message à clé venu du Rust (traduit par l'interface). */
export type { MessageCle as Message, ParamMessage } from "./i18n";
import type { MessageCle as Message, ParamMessage } from "./i18n";

/** Position et taille de la fenêtre (pixels physiques), préférence disposition.fenetre. */
export interface Geometrie {
  x: number;
  y: number;
  largeur: number;
  hauteur: number;
  agrandie: boolean;
}

/** Nouvelle version annoncée (maj.rs). */
export interface MajDisponible {
  version: string;
  notes: string;
}

/** Téléchargement : octets reçus, total s'il est annoncé. */
export interface MajProgression {
  recu: number;
  total: number | null;
}

export interface AccentSysteme {
  accent: string;
  clair: string;
  sombre: string;
}

export interface Demarrage {
  reglages: Reglages;
  erreurs_reglages: Message[];
  preferences: Record<string, unknown>;
  erreurs_preferences: Message[];
  chemin_preferences: string;
  accent_systeme: AccentSysteme | null;
  /** Langues d'affichage préférées de Windows (« fr-CH »…), vide si illisibles. */
  langues_systeme: string[];
  /** « À propos » : commit du build, Windows, WebView2. */
  build: { empreinte: string; date: string; modifie: boolean };
  windows: string;
  webview: string;
  chemin_reglages: string;
  chemin_protocole: string;
  version: string;
  simulateur: boolean;
  capture: string | null;
}

export interface InfoPort {
  nom: string;
  /** Nom de l'appareil (texte) ; port simulé : un message. */
  description: ParamMessage;
}

export interface LigneJournal {
  heure: string;
  message: Message;
  niveau: Niveau;
}

export interface Trame {
  lisible: string;
  hexa: string;
}

// ------------------------------------------------------------- Palinc
export type ActionPalinc =
  | "demarrer"
  | "precedent"
  | "suivant"
  | "redemarrer"
  | "tourner"
  | "pulse1"
  | "pulse2"
  | "pas"
  | "zero"
  | "aller"
  | "lire"
  | "protocoler"
  | "ne_pas_protocoler"
  | "reparer"
  | "sauvegarder"
  | "restaurer"
  | "table_calculee"
  | "tester"
  | "lire_brut";

export interface Assistant {
  page: number;
  calib_demarree: boolean;
  calib_validee: boolean;
  pulses1: number;
  pulses2: number;
  message: Message | null;
}

export interface ValeursProtocole {
  serie: string;
  type: string;
  adresse: string;
  pulses: string;
  i_repos: string;
  i_rot: string;
}

export interface Champs {
  adresse: string;
  nouvelle_adresse: string;
  nb_positions: string;
  grand: boolean;
  serie: string;
  i_repos: string;
  i_rot: string;
  position_calib: string;
  position_essai: string;
  protocole: ValeursProtocole;
  remarque: string;
  confirme: boolean;
  /** Module du tableau de Sierre choisi à droite (« » : aucun). */
  place: string;
  /** Cavalier « Jumper Test » posé : le module répond à 000. */
  cavalier: boolean;
  /** Table calculée : numéro de la palette visible. */
  palette_visible: string;
  /** Lecture à l'unité : commande (« 9C »), élément de calibration. */
  commande: string;
  element: string;
}

export interface LigneModule {
  adresse: number;
  type_texte: ParamMessage;
  position: string;
}

export interface Maj {
  adresse: string | null;
  nouvelle_adresse: string | null;
  nb_positions: string | null;
  grand: boolean | null;
  serie: string | null;
  position_essai: string | null;
  info_module: Message | null;
  protocole: ValeursProtocole | null;
  remarque: string | null;
  cavalier: boolean | null;
  module: LigneModule | null;
  module_retire: number | null;
  confirmer: { titre: Message; message: Message } | null;
}

export interface ResultatPalinc {
  assistant: Assistant;
  maj: Maj;
}

export interface ResultatModules {
  lignes: LigneModule[];
  unique: number | null;
  assistant: Assistant;
}

// ------------------------------------------------------------- apparence
export type Import =
  | { resultat: "annule" }
  | { resultat: "jeu"; jeu: import("./apparence/theme").Jeu }
  | { resultat: "refus"; erreurs: Message[] };

/** Résultat d'un import de paramètres (tout ou rien, validé par le Rust). */
export type ImportParametres =
  | { resultat: "annule" }
  | { resultat: "parametres"; preferences: Record<string, unknown>; reglages: Reglages }
  | { resultat: "refus"; erreurs: Message[] };
