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
  /** Absent : ni compte, ni veille. */
  veille?: EtatVeille | undefined;
}

/** Ce que montre le tableau quand la durée de l'affichage est écoulée. */
export type Veille = "bleu" | "bini";

/** `fin` : ms depuis 1970. `ensuite` : ce qui suivra vraiment ; `raison` :
 *  pourquoi ce n'est pas BINI alors qu'il est choisi. */
export type EtatVeille =
  | { etat: "compte"; fin: number; ensuite: Veille; raison: Message | null }
  | { etat: "en_veille"; montre: Veille; raison: Message | null };

export interface Parametres {
  envoi_seul: boolean;
  maintenir: boolean;
  adresse: number;
  /** affichage.duree_min : 0 = sans limite. */
  duree_min: number;
  /** affichage.veille */
  veille: Veille;
  /** « Vérifier après », en secondes, pour BINI, le bleu et les trains du suivi ;
   *  null : pas de relecture. */
  verification: number | null;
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

// ------------------------------------------------------------- tableau choisi
export type EtatPanneau = "essaye" | "controle_sur_document" | "non_controle";
export type FonctionModule = "heure" | "minute" | "retard" | "categorie" | "via" | "remarque" | "destination" | "autre";

/** Tableau choisi, tel qu'il est enregistré (préférence panneau.choisi). */
export interface ChoixPanneau {
  id: string;
  gare: string;
  voie: string | null;
  type: string;
  /** Ses textes étaient connus au moment du choix : si son fichier manque
   *  ensuite, l'application bloque au lieu de prendre le tableau sans textes du
   *  même nom. */
  textes: boolean;
}

/** Une ligne de la liste des tableaux. */
export interface ResumePanneau {
  id: string;
  gare: string;
  type: string;
  /** null : voies inconnues. */
  voies: string[] | null;
  variante: string | null;
  etat: EtatPanneau;
  textes: boolean;
  bini: boolean;
  id_api: number | null;
  /** Partie de la gare, et remarque de la liste publique (en français). */
  lieu: string | null;
  remarque: string | null;
  /** Type non pris en charge : la raison (null : peut se choisir). */
  refus: Message | null;
}

export interface ModuleVue {
  cle: string;
  nom: Message;
  fonction: FonctionModule;
  numero: number;
  ligne: number;
  x_mm: number;
  y_mm: number;
  largeur_mm: number;
  hauteur_mm: number;
  positions: number;
  neutre: number;
  /** Textes connus ; sinon les palettes se montrent par leur numéro. */
  textes: boolean;
}

export interface PaletteVue {
  position: number;
  /** Position décrite par le tableau ; faux : son texte est inconnu. */
  connue: boolean;
  texte: string;
  fond: string;
  couleur_texte: string;
  italique: boolean;
  oeil: boolean;
  zone_gauche: string | null;
  /** Couleurs de la zone gauche (null ou absent : noir sur blanc). */
  zone_gauche_fond?: string | null;
  zone_gauche_texte?: string | null;
  cartouche: string | null;
}

export interface PaletteVisee {
  module: string;
  position: number;
}

/** Le tableau tel que l'interface le dessine (Rust, panneau.rs). */
export interface PanneauVue extends ResumePanneau {
  nom: Message;
  voie: string | null;
  /** Mot de la plaque de voie (« Voie », « Gleis »), jamais traduit ; null : pas
   *  connu pour cette gare. Un choix à la main passe devant (`Panneau.motVoie`). */
  mot_voie: string | null;
  ordre_prouve: boolean;
  /** Envoi permis sans question. Faux aussi pour un tableau sans textes dont
   *  l'ordre est prouvé : son nombre de palettes est supposé. */
  ordre_confirme: boolean;
  /** Identifiant et empreinte de la disposition, retenus après un accord : une
   *  disposition changée redemande l'accord. */
  cle_ordre: string;
  /** Programmation des modules permise (Sierre seulement). */
  ecritures: boolean;
  /** Tableau enregistré introuvable : toute opération est refusée. */
  bloque: Message | null;
  lignes: number;
  sans_plaque: boolean;
  places_vides: { ligne: number; x_mm: number; largeur_mm: number }[];
  /** Dans l'ordre du message. */
  modules: ModuleVue[];
  palettes: Record<string, PaletteVue[]>;
  /** État effectif : celui du tableau, puis les choix faits à la main. */
  obsoletes: Record<string, number[]>;
  /** Choix faits à la main : { module: { position: obsolète ? } }. */
  obsoletes_perso: Record<string, Record<string, boolean>>;
  bini_palettes: PaletteVisee[];
  raison_bini: Message | null;
  r4_attendu: string;
}

export interface ListePanneaux {
  panneaux: ResumePanneau[];
  /** Fichiers importés refusés, avec leurs raisons. */
  erreurs: Message[];
}

export interface ImportCatalogue {
  importes: string[];
  refuses: Message[];
}

/** Dernier affichage parti vers le tableau (événement `envoye`). */
export interface Envoi {
  genre: "affichage" | "bini" | "bleu";
  /** Envoyé par « Comme en gare ». */
  suivi: boolean;
  positions: number[];
}

// ------------------------------------------------------------- Comme en gare
export type PhaseGare = "arret" | "chargement" | "train" | "terminus" | "aucun_train" | "hors_ligne";

export interface TrainGare {
  nom: string;
  destination: string;
  /** Heure prévue à l'horaire, « 22:28 ». */
  heure: string;
  /** Minutes ; null : pas de temps réel (ce n'est pas « à l'heure »). */
  retard: number | null;
  voie: string;
  /** Non nulle si le train a changé de voie. */
  voie_prevue: string | null;
  supprime: boolean;
  terminus: boolean;
}

export interface EtatGare {
  actif: boolean;
  phase: PhaseGare;
  voie: string | null;
  train: TrainGare | null;
  /** Ce que le tableau montre, ou montrerait. */
  positions: number[] | null;
  /** Faux : aperçu seulement (tableau non connecté). */
  envoye: boolean;
  /** Textes sans palette : module laissé au bleu. */
  manques: Message[];
  obsoletes: PaletteVisee[];
  /** Requêtes, en ms depuis 1970. */
  derniere: number | null;
  prochaine: number | null;
  message: Message | null;
  /** L'horloge du PC est fausse : dit en plus de `message`, n'arrête rien. */
  horloge: Message | null;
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
  panneau: PanneauVue;
  /** Fichiers importés refusés, ou tableau enregistré introuvable. */
  erreurs_panneaux: Message[];
  chemin_panneaux: string;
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
