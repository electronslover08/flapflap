// Accès aux commandes et événements Rust. L'interface ne touche jamais
// directement au port série ni aux fichiers.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { BarreTitre, Jeu } from "./apparence/theme";
import { estMessage, traduireMessage, type Texte } from "./i18n";
import type {
  AccentSysteme,
  ActionPalinc,
  Champs,
  ChoixPanneau,
  Demarrage,
  EtatGare,
  EtatService,
  Envoi,
  Geometrie,
  Import,
  ImportCatalogue,
  ImportParametres,
  InfoPort,
  LigneJournal,
  ListePanneaux,
  MajDisponible,
  MajProgression,
  Message,
  PanneauVue,
  Parametres,
  ParametresConnexion,
  Reglages,
  ResultatModules,
  ResultatPalinc,
  Theme,
  Trame,
} from "./types";

export const api = {
  demarrage: () => invoke<Demarrage>("demarrage"),
  uiPrete: () => invoke<void>("ui_prete"),
  listerPorts: () => invoke<InfoPort[]>("lister_ports"),
  etatService: () => invoke<EtatService>("etat_service"),
  parametres: (parametres: Parametres) => invoke<void>("parametres", { parametres }),
  detailOctets: (actif: boolean) => invoke<void>("detail_octets", { actif }),
  composer: (positions: number[], adresse: number) => invoke<Trame>("composer", { positions, adresse }),

  connecter: (connexion: ParametresConnexion) => invoke<void>("connecter", { connexion }),
  deconnecter: () => invoke<void>("deconnecter"),
  afficher: (positions: number[], verifier: boolean, delai: number) =>
    invoke<void>("afficher", { positions, verifier, delai }),
  /** Tous les modules sur la palette bleue. */
  effacer: () => invoke<void>("effacer"),
  /** Les palettes BINI du tableau courant, le reste au bleu. */
  bini: () => invoke<void>("bini"),
  lireEtat: () => invoke<void>("lire_etat"),
  reinitialiser: () => invoke<void>("reinitialiser"),
  chercherTableau: () => invoke<number | null>("chercher_tableau"),
  arreterRecherche: () => invoke<void>("arreter_recherche"),
  chercherModules: () => invoke<ResultatModules>("chercher_modules"),
  palinc: (action: ActionPalinc, champs: Champs) => invoke<ResultatPalinc>("palinc", { action, champs }),

  // tableau choisi : l'interface enregistre elle-même le choix (préférences)
  listerPanneaux: () => invoke<ListePanneaux>("lister_panneaux"),
  choisirPanneau: (choix: ChoixPanneau) => invoke<PanneauVue>("choisir_panneau", { choix }),
  /** Vue d'un tableau, sans rien changer. */
  apercuPanneau: (choix: ChoixPanneau) => invoke<PanneauVue>("apercu_panneau", { choix }),
  confirmerOrdre: () => invoke<void>("confirmer_ordre"),
  /** null : boîte de dialogue fermée. */
  importerCatalogue: (titre: string, filtre: string, dossier: boolean) => invoke<ImportCatalogue | null>("importer_catalogue", { titre, filtre, dossier }),

  /** Palette rendue obsolète ou valable à la main (null : état d'origine), pour
   *  le tableau courant, même connecté ; n'envoie rien au tableau. */
  definirObsolete: (module: string, position: number, obsolete: boolean | null) => invoke<PanneauVue>("definir_obsolete", { module, position, obsolete }),
  retablirObsoletes: () => invoke<PanneauVue>("retablir_obsoletes"),

  // « Comme en gare » : aucune requête avant gareDemarrer
  gareDemarrer: (voie: string, biniTerminus: boolean) => invoke<EtatGare>("gare_demarrer", { voie, biniTerminus }),
  gareRegler: (biniTerminus: boolean) => invoke<EtatGare>("gare_regler", { biniTerminus }),
  gareArreter: () => invoke<EtatGare>("gare_arreter"),
  gareEtat: () => invoke<EtatGare>("gare_etat"),

  enregistrerReglages: (reglages: Reglages) => invoke<void>("enregistrer_reglages", { reglages }),
  choisirTheme: (theme: Theme) => invoke<void>("choisir_theme", { theme }),
  appliquerFenetre: (fond: string, barre: BarreTitre | null) => invoke<boolean>("appliquer_fenetre", { fond, barre }),
  accentSysteme: () => invoke<AccentSysteme | null>("accent_systeme"),
  enregistrerPreferences: (preferences: Record<string, unknown>) => invoke<Message[]>("enregistrer_preferences", { preferences }),
  exporterJeu: (jeu: Jeu, nomFichier: string, titre: string, filtre: string) =>
    invoke<string | null>("exporter_jeu", { jeu, nomFichier, titre, filtre }),
  importerJeu: (titre: string, filtre: string) => invoke<Import>("importer_jeu", { titre, filtre }),
  ouvrirDossierPalinc: () => invoke<void>("ouvrir_dossier_palinc"),
  quitter: () => invoke<void>("quitter"),
  /** Relance avec ou sans le matériel simulé (réglages déjà enregistrés). */
  relancer: (simulateur: boolean) => invoke<void>("relancer", { simulateur }),

  // mises à jour (refusées avec le matériel simulé)
  majChercher: () => invoke<MajDisponible | null>("maj_chercher"),
  majTelecharger: () => invoke<void>("maj_telecharger"),
  /** Ne revient qu'en cas de refus ou d'échec : l'application se termine. */
  majInstaller: () => invoke<void>("maj_installer"),

  // mode --simulateur et captures d'écran seulement (refusés sinon par le Rust)
  simulateur: (action: "debrancher" | "mode_test" | "ecart" | "module_deregle" | "autre_type") => invoke<void>("simulateur", { action }),
  exporterParametres: (preferences: Record<string, unknown>, reglages: Reglages, nomFichier: string, titre: string, filtre: string) =>
    invoke<string | null>("exporter_parametres", { preferences, reglages, nomFichier, titre, filtre }),
  importerParametres: (titre: string, filtre: string) => invoke<ImportParametres>("importer_parametres", { titre, filtre }),
  /** Langue effective de l'interface : le Rust traduit le titre de la fenêtre. */
  definirLangue: (langue: string) => invoke<void>("definir_langue", { langue }),
  exporterDiagnostic: (journal: string[], preferences: Record<string, unknown>, reglages: Reglages, langue: string, nomFichier: string, titre: string, filtre: string) =>
    invoke<string | null>("exporter_diagnostic", { journal, preferences, reglages, langue, nomFichier, titre, filtre }),
  /** Position et taille actuelles (null : fenêtre réduite). */
  geometrieFenetre: () => invoke<Geometrie | null>("geometrie_fenetre"),
  temoinCapture: (contenu: string) => invoke<void>("temoin_capture", { contenu }),

  surJournal: (f: (l: LigneJournal) => void): Promise<UnlistenFn> => listen<LigneJournal>("journal", (e) => f(e.payload)),
  surEtat: (f: (e: EtatService) => void): Promise<UnlistenFn> => listen<EtatService>("etat", (e) => f(e.payload)),
  surAlertes: (f: (a: Message[]) => void): Promise<UnlistenFn> => listen<Message[]>("alertes", (e) => f(e.payload)),
  surRelu: (f: (p: (number | null)[] | null) => void): Promise<UnlistenFn> =>
    listen<(number | null)[] | null>("relu", (e) => f(e.payload)),
  surEnvoye: (f: (e: Envoi) => void): Promise<UnlistenFn> => listen<Envoi>("envoye", (e) => f(e.payload)),
  surGare: (f: (e: EtatGare) => void): Promise<UnlistenFn> => listen<EtatGare>("gare", (e) => f(e.payload)),
  surProgression: (f: (a: number | null) => void): Promise<UnlistenFn> =>
    listen<number | null>("progression", (e) => f(e.payload)),
  surMajProgression: (f: (p: MajProgression) => void): Promise<UnlistenFn> =>
    listen<MajProgression>("maj_progression", (e) => f(e.payload)),
  surFermeture: (f: () => void): Promise<UnlistenFn> => listen("fermeture", () => f()),
  surAccent: (f: (a: AccentSysteme | null) => void): Promise<UnlistenFn> =>
    listen<AccentSysteme | null>("accent", (e) => f(e.payload)),
};

/** Message lisible d'une erreur renvoyée par une commande : un message à clé
 *  (traduit), une liste de messages (jeux importés), ou une erreur JavaScript. */
export function texteErreur(e: unknown): string {
  if (typeof e === "string") return e;
  if (estMessage(e)) return traduireMessage(e);
  if (Array.isArray(e) && e.every(estMessage)) return e.map(traduireMessage).join(" ");
  return e instanceof Error ? e.message : String(e);
}

/** Comme texteErreur, mais un message à clé reste un code (retraduit si la
 *  langue change, au journal et dans la barre d'état). */
export function messageErreur(e: unknown): Texte {
  return estMessage(e) ? e : texteErreur(e);
}
