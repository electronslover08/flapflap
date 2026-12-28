// Faux côté Rust pour les tests de l'interface entière : commandes et événements
// de Tauri, un tableau choisi, un suivi. Il note chaque appel ; les règles
// (refus, contrôles) sont celles du Rust, testées là-bas.

import { defauts } from "../src/preferences";
import { vueSierre } from "../src/panneau";
import type { ChoixPanneau, Demarrage, EtatGare, EtatService, PanneauVue, ResumePanneau } from "../src/types";
import { resume, vueSansTextes, vueValbourg } from "./fictifs";

type Args = Record<string, unknown>;

export const GARE_ARRET: EtatGare = {
  actif: false, phase: "arret", voie: null, train: null, positions: null, envoye: false, manques: [], obsoletes: [], derniere: null, prochaine: null, message: null, horloge: null,
};
export const LIBRE: EtatService = { connecte: false, cible: null, port: null, occupe: false, recherche: null, simulateur: true };

export class FauxTauri {
  appels: { cmd: string; args: Args }[] = [];
  vue: PanneauVue = vueSierre();
  etat: EtatService = { ...LIBRE };
  gare: EtatGare = GARE_ARRET;
  /** Tableau enregistré par `choisir_panneau`, et par lui seul. */
  choisi: ChoixPanneau | null = null;
  /** Dernières préférences enregistrées. */
  preferences: Record<string, unknown> | null = null;
  reglages: Record<string, unknown> | null = null;
  refus: Record<string, unknown> = {};
  importes: ResumePanneau[] = [];
  private readonly ecoutes = new Map<string, ((e: { payload: unknown }) => void)[]>();

  /** Commandes reçues, dans l'ordre, pour ces noms. */
  recues(...noms: string[]): string[] {
    return this.appels.map((a) => a.cmd).filter((c) => noms.includes(c));
  }

  emettre(evenement: string, payload: unknown): void {
    for (const f of this.ecoutes.get(evenement) ?? []) f({ payload });
  }

  changerEtat(sur: Partial<EtatService>): void {
    this.etat = { ...this.etat, ...sur };
    this.emettre("etat", this.etat);
  }

  listen = (evenement: string, f: (e: { payload: unknown }) => void): Promise<() => void> => {
    this.ecoutes.set(evenement, [...(this.ecoutes.get(evenement) ?? []), f]);
    return Promise.resolve(() => undefined);
  };

  invoke = (cmd: string, args: Args = {}): Promise<unknown> => {
    this.appels.push({ cmd, args });
    if (cmd in this.refus) return Promise.reject(this.refus[cmd] as Error);
    return Promise.resolve(this.repondre(cmd, args));
  };

  private pourChoix(c: ChoixPanneau): PanneauVue {
    if (c.id === "valbourg-5") return vueValbourg();
    if (c.id === "sierre-voie-3") return vueSierre();
    return vueSansTextes(c.type, { id: c.id, gare: c.gare, voie: c.voie, nom: { cle: "panneau.nom", params: { gare: c.gare, voie: c.voie ?? "" } } });
  }

  private repondre(cmd: string, args: Args): unknown {
    switch (cmd) {
      case "demarrage":
        throw new Error("jamais par main() dans les tests");
      case "etat_service":
        return this.etat;
      case "gare_etat":
        return this.gare;
      case "gare_demarrer":
        this.gare = { ...GARE_ARRET, actif: true, phase: "chargement", voie: args["voie"] as string };
        this.emettre("gare", this.gare);
        return this.gare;
      case "gare_arreter":
        this.gare = { ...GARE_ARRET, message: { cle: "gare.arrete" } };
        this.emettre("gare", this.gare);
        return this.gare;
      case "exporter_diagnostic":
        return null;
      case "gare_regler":
        return this.gare;
      case "lister_ports":
        return [{ nom: "COM3", description: "Adaptateur" }];
      case "composer":
        return { lisible: "<SOH>", hexa: "01" };
      case "lister_panneaux":
        return { panneaux: [vueSierre(), vueValbourg(), ...this.importes, resume("montclair-1", "Montclair", "P5(3)", ["1", "2"]), resume("montclair-2", "Montclair", "P5(2)", ["2"]), resume("rivebelle-p7v5", "Rivebelle-les-Bains", "P7v(5)", null, { refus: { cle: "panneau.non_pris_en_charge", params: { raison: { cle: "panneau.raison.lettres" } } } })], erreurs: [] };
      case "panneau_courant":
        return this.vue;
      case "choisir_panneau":
        this.choisi = args["choix"] as ChoixPanneau;
        this.vue = this.pourChoix(this.choisi);
        this.emettre("journal", { heure: "12:00:00", message: { cle: "service.panneau_choisi", params: { panneau: this.vue.nom } }, niveau: "info" });
        return this.vue;
      case "apercu_panneau":
        return this.pourChoix(args["choix"] as ChoixPanneau);
      case "definir_obsolete": {
        const { module, position, obsolete } = args as { module: string; position: number; obsolete: boolean | null };
        const perso = structuredClone(this.vue.obsoletes_perso);
        const m = (perso[module] ??= {});
        if (obsolete === null) delete m[String(position)];
        else m[String(position)] = obsolete;
        if (!Object.keys(m).length) delete perso[module];
        const origine = this.pourChoix({ id: this.vue.id, gare: this.vue.gare, voie: this.vue.voie, type: this.vue.type, textes: this.vue.textes }).obsoletes[module] ?? [];
        const effectif = new Set(origine);
        for (const [k, b] of Object.entries(m)) b ? effectif.add(Number(k)) : effectif.delete(Number(k));
        const obsoletes = { ...this.vue.obsoletes, [module]: [...effectif].sort((a, b) => a - b) };
        const bini = this.vue.bini_palettes.find((v) => obsoletes[v.module]?.includes(v.position));
        this.vue = { ...this.vue, obsoletes, obsoletes_perso: perso, raison_bini: bini ? { cle: "affichage.bini_obsolete", params: { textes: "svpl." } } : null };
        return this.vue;
      }
      case "retablir_obsoletes":
        return (this.vue = this.pourChoix({ id: this.vue.id, gare: this.vue.gare, voie: this.vue.voie, type: this.vue.type, textes: this.vue.textes }));
      case "enregistrer_preferences":
        this.preferences = structuredClone(args["preferences"] as Record<string, unknown>);
        return [];
      case "enregistrer_reglages":
        this.reglages = structuredClone(args["reglages"] as Record<string, unknown>);
        return undefined;
      default:
        return undefined;
    }
  }

  demarrage(sur: Partial<Demarrage> = {}): Demarrage {
    return {
      reglages: { version: 1, port: "COM3", liaison: "envoi_seul", adresse: 20, delai_verif: 13, maintenir: false, theme: "light", journal_ouvert: false, composition: {} },
      erreurs_reglages: [], preferences: defauts(), erreurs_preferences: [], chemin_preferences: "C:\\essai\\preferences.json", accent_systeme: null, langues_systeme: ["fr-CH"],
      build: { empreinte: "0000000", date: "2026-01-01", modifie: false }, windows: "Windows 11", webview: "130", chemin_reglages: "C:\\essai\\reglages.json", chemin_protocole: "C:\\essai\\Palinc.log",
      version: "0.0.0", simulateur: false, capture: null, panneau: this.vue, erreurs_panneaux: [], chemin_panneaux: "C:\\essai\\panneaux", ...sur,
    };
  }
}
