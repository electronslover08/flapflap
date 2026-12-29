// @vitest-environment happy-dom
// Parcours de TOUTES les vues et de TOUS les dialogues de l'application réelle
// (faux côté Rust) : chaque bouton a une description, qui n'est pas son libellé,
// dite dans la langue de l'interface ; un bouton grisé dit pourquoi. Puis, un
// test par option : ce qui en dépend est caché, et apparaît avec elle.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { FauxTauri } from "../donnees-test/faux_tauri";
import { vueSansTextes, vueValbourg } from "../donnees-test/fictifs";
import type { Demarrage, EtatGare, TrainGare } from "./types";

const faux = vi.hoisted(() => ({ courant: null as unknown }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: (c: string, a: Record<string, unknown>) => (faux.courant as { invoke: (c: string, a: Record<string, unknown>) => Promise<unknown> } | null)?.invoke(c, a) ?? (c === "demarrage" ? Promise.reject(new Error("pas encore")) : Promise.resolve()) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: (e: string, f: (e: { payload: unknown }) => void) => (faux.courant as { listen: (e: string, f: (e: { payload: unknown }) => void) => Promise<() => void> } | null)?.listen(e, f) ?? Promise.resolve(() => undefined) }));
vi.mock("./palettes/rendu", async (original) => ({ ...(await original<object>()), mesureurCanvas: () => ({ largeur: (x: string) => x.length * 7, interligne: () => 16 }) }));

import { fermerCalque } from "./composants/calques";
import { texteVeille } from "./vues/suivi";
import { confirmer } from "./composants/dialogue";
import { definirLangue, traduireMessage } from "./i18n";
import { jouerCapture } from "./capture";
import { App } from "./main";
import { changerPanneau, panneau, vueSierre } from "./panneau";

let tauri: FauxTauri;
const calme = async () => {
  for (let i = 0; i < 12; i++) await Promise.resolve();
  await new Promise((r) => setTimeout(r, 0));
};

/** Une application enregistre 0,5 à 1 s après un changement, par une minuterie :
 *  sans attendre, ses commandes arriveraient au test suivant. */
let lancee: App | null = null;
async function terminer(): Promise<void> {
  const app = lancee;
  lancee = null;
  if (app) await Promise.all([app.sauvegarder(), app.prefs.maintenant()]);
}

async function lancer(sur: Partial<Demarrage> = {}, preparer: (f: FauxTauri) => void = () => undefined): Promise<App> {
  await terminer();
  document.body.innerHTML = '<div id="app"></div>';
  tauri = new FauxTauri();
  preparer(tauri);
  faux.courant = tauri;
  const app = new App(tauri.demarrage(sur));
  lancee = app;
  await app.initialiser();
  await calme();
  return app;
}

const visible = (el: Element) => !el.closest("[hidden]");
const bouton = (texte: string, racine: ParentNode = document) => [...racine.querySelectorAll<HTMLButtonElement>("button")].find((b) => visible(b) && b.textContent?.trim() === texte);

/** Boutons sans description correcte, dans tout le document (cachés compris :
 *  un bouton caché aujourd'hui se montre demain). */
function fautes(): string[] {
  const sortie: string[] = [];
  for (const b of document.querySelectorAll<HTMLElement>("button, summary, [role=button]")) {
    const libelle = (b.getAttribute("aria-label") ?? b.textContent ?? "").trim();
    const nom = `<${b.tagName.toLowerCase()} class="${b.className}"> « ${libelle} »`;
    const titre = b.title.trim();
    if (!("info" in b.dataset)) sortie.push(`${nom} : pas de description`);
    else if (!titre) sortie.push(`${nom} : description vide`);
    else if (titre === libelle || titre === (b.textContent ?? "").trim()) sortie.push(`${nom} : la description répète le libellé`);
    else if (/undefined|\{\w+\}/.test(titre)) sortie.push(`${nom} : texte non rempli « ${titre} »`);
  }
  return sortie;
}

const TRAIN: TrainGare = { nom: "RZ 12", destination: "Montclair", heure: "14:32", retard: 3, voie: "3", voie_prevue: null, supprime: false, terminus: false };
const suivi = (sur: Partial<EtatGare> = {}): Partial<EtatGare> => ({ actif: true, phase: "train", voie: "3", train: TRAIN, positions: vueSierre().modules.map((m) => m.neutre), envoye: true, manques: [], obsoletes: [], derniere: 0, prochaine: 60000, message: null, horloge: null, ...sur });

/** Ouvre une à une toutes les vues et tous les dialogues ; `voir` après chacun. */
async function parcourir(app: App, voir: (ou: string) => void): Promise<void> {
  const accepter = () => document.querySelectorAll("dialog").forEach((d) => d.close());
  voir("affichage, déconnecté");
  tauri.changerEtat({ connecte: true, cible: "tableau", port: "COM3" });
  voir("affichage, connecté");
  tauri.changerEtat({ occupe: true });
  voir("affichage, occupé");
  tauri.changerEtat({ occupe: false });
  tauri.emettre("gare", suivi());
  voir("comme en gare");
  tauri.emettre("gare", { actif: false, phase: "arret" });
  app.liaisons.relecture.checked = true;
  app.changerLiaison(false);
  voir("affichage, avec relecture");
  tauri.emettre("alertes", [{ cle: "gare.arrete" }]);
  app.basculerJournal(true);
  app.basculerAide();
  voir("alerte, journal et aide");
  fermerCalque();
  for (const mode of ["afficher", "signaler", "cacher"]) {
    app.prefs.set("disposition.palettes_obsoletes", mode);
    app.liste.ouvrir(app.affichage.selecteur("categorie"), "");
    voir(`liste des palettes, ${mode}`);
    fermerCalque();
  }
  app.montrerVue("modules");
  for (const page of [0, 1, 2, 3, 4, 5]) {
    app.modules.rendre({ page, calib_demarree: page > 2, calib_validee: page > 3, pulses1: 0, pulses2: 0, message: null });
    voir(`modules, page ${page}`);
  }
  // bus des modules ouvert : descriptions des actions, plus des raisons
  tauri.changerEtat({ cible: "modules" });
  for (const page of [1, 3, 4]) {
    app.modules.rendre({ page, calib_demarree: page > 2, calib_validee: page > 3, pulses1: 0, pulses2: 0, message: null });
    app.majBoutons();
    voir(`modules connectés, page ${page}`);
  }
  tauri.changerEtat({ cible: "tableau" });
  for (const phase of ["repos", "recherche", "disponible", "telechargement", "installation", "a_jour"] as const) {
    app.maj.montrer({ phase, maj: { version: "9.9.9", notes: "Essai" }, reporte: false, question: phase === "repos" });
    voir(`mise à jour, ${phase}`);
  }
  await app.changerObsolete("destination", 4);
  app.maintenir.checked = true;
  app.maintenir.dispatchEvent(new Event("change"));
  app.prefs.set("affichage.duree_min", 30);
  for (const b of [...document.querySelectorAll<HTMLButtonElement>(".onglet-section")]) {
    app.ouvrirParametres(b.dataset["section"]);
    await calme();
    voir(`paramètres, ${b.dataset["section"]}`);
  }
  document.querySelector<HTMLButtonElement>("[data-document=licences]")?.click();
  await vi.waitFor(() => expect(document.querySelector("dialog.document")).not.toBeNull());
  voir("licences");
  accepter();
  app.ouvrirApparence();
  app.pageApparence.creerDepuis("dracula");
  voir("éditeur de couleurs");
  bouton(document.documentElement.lang.startsWith("de") ? "Speichern" : "Enregistrer")?.click();
  voir("jeu personnel dans la liste");
  accepter();
  for (const etape of ["accueil", "panneau", "securite", "connexion", "fin"]) {
    app.ouvrirAssistant(etape);
    await calme();
    voir(`assistant, ${etape}`);
  }
  accepter();
  void confirmer({ titre: "t", message: "m", action: "a", info: "info.confirmer.ordre" });
  voir("confirmation");
  accepter();
}

beforeEach(() => {
  Element.prototype.scrollIntoView = () => undefined;
});
afterEach(async () => {
  await terminer();
  document.querySelectorAll("dialog").forEach((d) => d.close());
  fermerCalque();
  changerPanneau(vueSierre());
  definirLangue("fr");
});

describe("description au survol", () => {
  it("tous les boutons de toutes les vues et de tous les dialogues", async () => {
    const app = await lancer();
    const vues: string[] = [];
    await parcourir(app, (ou) => {
      vues.push(ou);
      expect(fautes(), ou).toEqual([]);
    });
    expect(vues.length).toBeGreaterThan(35);
  });

  it("grisé, un bouton ne garde jamais la description de son action : il dit pourquoi", async () => {
    const app = await lancer();
    const actif = new Map<HTMLButtonElement, Set<string>>();
    const inactif = new Map<HTMLButtonElement, Set<string>>();
    await parcourir(app, () => {
      for (const b of document.querySelectorAll("button")) {
        const m = b.disabled ? inactif : actif;
        m.set(b, (m.get(b) ?? new Set()).add(b.title));
      }
    });
    const sansRaison = [...inactif].flatMap(([b, titres]) => [...titres].filter((x) => actif.get(b)?.has(x)).map((x) => `${b.className} « ${b.textContent?.trim()} » : ${x}`));
    expect(inactif.size).toBeGreaterThan(10);
    expect(sansRaison).toEqual([]);
  });

  it("l'autre langue à chaud : aucune description ne reste en français", async () => {
    const app = await lancer();
    const francais = new Set<string>();
    await parcourir(app, () => document.querySelectorAll<HTMLElement>("[data-info]").forEach((b) => francais.add(b.title)));
    app.prefs.set("general.langue", "de");
    await calme();
    expect(document.documentElement.lang).toMatch(/^de/);
    const restees = () => [...document.querySelectorAll<HTMLElement>("[data-info]")].filter((b) => francais.has(b.title)).map((b) => `${b.className} : ${b.title}`);
    await parcourir(app, (ou) => {
      expect(fautes(), ou).toEqual([]);
      expect(restees(), ou).toEqual([]);
    });
  });

  it("un bouton grisé dit pourquoi, puis reprend sa description", async () => {
    const app = await lancer();
    const { btAfficher, btBini } = app.affichage;
    expect(btAfficher.disabled).toBe(true);
    expect(btAfficher.title).toContain("Connecte-toi au tableau");
    tauri.changerEtat({ connecte: true, cible: "tableau", port: "COM3" });
    expect(btAfficher.disabled).toBe(false);
    expect(btAfficher.title).toContain("Ctrl+Entrée");
    // textes réels des palettes
    expect(btBini.title).toContain("Ne montez pas · svpl.");
    expect(btBini.title).toMatch(/8\s+min/);
  });

  it("nom accessible = libellé : la description n'est pas dans le nom", async () => {
    const app = await lancer();
    for (const b of [app.affichage.btAfficher, app.affichage.btBini, app.affichage.btEffacer, app.affichage.suivi.bouton]) {
      expect(b.hasAttribute("aria-label")).toBe(false);
      expect(b.hasAttribute("aria-describedby")).toBe(false);
      expect(b.textContent?.trim()).not.toBe("");
    }
  });
});

describe("éléments liés à une option", () => {
  it("« Comme en gare » : la case et le bandeau n'existent que pendant le suivi", async () => {
    const app = await lancer();
    const s = app.affichage.suivi;
    expect(visible(s.etiquetteBini)).toBe(false);
    s.bouton.click();
    await calme();
    expect(tauri.recues("gare_demarrer")).toHaveLength(1);
    expect(visible(s.etiquetteBini)).toBe(true);
    expect(s.bouton.textContent).toContain("Arrêter le suivi");
    s.bouton.click();
    await calme();
    expect(visible(s.etiquetteBini)).toBe(false);
    // l'option reste accessible dans les Paramètres
    app.ouvrirParametres("panneau");
    expect(visible(document.querySelector("#reglage-gare-bini_terminus") ?? s.etiquetteBini)).toBe(true);
  });

  it("relecture : « Lire l'état », vérification et recherche d'adresse", async () => {
    const app = await lancer();
    app.ouvrirParametres("connexion");
    const lies = () => [app.affichage.btEtat, app.btChercher, app.verifier].map((x) => visible(x));
    expect(lies()).toEqual([false, false, false]);
    app.liaisons.relecture.checked = true;
    app.changerLiaison(false);
    expect(lies()).toEqual([true, true, true]);
    app.liaisons.envoi_seul.checked = true;
    app.changerLiaison(false);
    expect(lies()).toEqual([false, false, false]);
  });

  it("relecture inactive : Ctrl+L n'envoie rien", async () => {
    const app = await lancer();
    tauri.changerEtat({ connecte: true, cible: "tableau", port: "COM3" });
    app.executer("lire");
    await calme();
    expect(tauri.recues("lire_etat")).toEqual([]);
    app.liaisons.relecture.checked = true;
    app.changerLiaison(false);
    app.executer("lire");
    await calme();
    expect(tauri.recues("lire_etat")).toEqual(["lire_etat"]);
  });

  it("palettes obsolètes : cases seulement avec « signaler » et « cacher », bouton « Montrer » seulement avec « cacher »", async () => {
    const app = await lancer();
    const etat = (mode: string) => {
      app.prefs.set("disposition.palettes_obsoletes", mode);
      app.liste.ouvrir(app.affichage.selecteur("categorie"), "");
      const r = [app.liste.element.querySelectorAll(".case-obsolete").length > 0, visible(app.liste.btMontrer)];
      fermerCalque();
      return r;
    };
    expect(etat("afficher")).toEqual([false, false]);
    expect(etat("signaler")).toEqual([true, false]);
    expect(etat("cacher")).toEqual([true, true]);
  });

  it("« Rétablir l'état d'origine » : seulement s'il y a des palettes changées, même en cherchant", async () => {
    const app = await lancer();
    app.ouvrirParametres("disposition");
    const retablir = () => bouton("Rétablir l'état d'origine");
    expect(retablir()).toBeUndefined();
    const r = document.querySelector<HTMLInputElement>("#recherche-parametres");
    if (!r) throw new Error("recherche absente");
    r.value = "obsolètes";
    r.dispatchEvent(new Event("input"));
    expect(retablir()).toBeUndefined();
    r.value = "";
    r.dispatchEvent(new Event("input"));
    await app.changerObsolete("destination", 4);
    expect(retablir()).toBeDefined();
    retablir()?.click();
    await calme();
    expect(tauri.recues("retablir_obsoletes")).toHaveLength(1);
    expect(retablir()).toBeUndefined();
  });

  it("mode développeur : ses éléments sont cachés sans lui", async () => {
    const app = await lancer();
    expect([...app.langue.options].map((o) => o.value)).not.toContain("pseudo");
    app.prefs.set("avance.mode_developpeur", true);
    await calme();
    expect([...app.langue.options].map((o) => o.value)).toContain("pseudo");
  });

  it("composer : un bouton par module dans le tableau, l'heure réelle dessous, puis le reste", async () => {
    const app = await lancer();
    const a = app.affichage;
    const cles = [...a.compo.element.querySelectorAll("button")].map((b) => b.id.replace("selecteur-", ""));
    expect(cles).toEqual(["heure", "minute", "retard", "categorie", "via1", "remarque", "via2", "destination"]);
    // rien à part les cases du tableau n'ouvre une liste de palettes
    expect(document.querySelectorAll("#vue-affichage [aria-haspopup=listbox]")).toHaveLength(cles.length);
    // un seul tableau en envoi seul ; tous les blocs à la suite, dans l'ordre de la page
    expect([...document.querySelectorAll<HTMLElement>("#vue-affichage .toile")].filter(visible)).toHaveLength(1);
    const lignes = [...document.querySelectorAll(".affichage > .bloc > *")];
    const rang = (x: Element) => lignes.findIndex((y) => y.contains(x));
    expect(rang(a.btMaintenant)).toBe(rang(a.compo.element) + 1);
    for (const x of [a.suivi.element, a.suivi.bouton, a.btEffacer, a.btBini, a.btAfficher]) expect(rang(x)).toBeGreaterThan(rang(a.btMaintenant));
    expect(a.btMaintenant.textContent).toBe("Choisir l'heure réelle");
    a.selecteur("destination").bouton.click();
    expect(app.liste.ouvert()).toBe(true);
    app.liste.taper("laus");
    app.liste.touche({ key: "Enter", preventDefault: () => undefined });
    await calme();
    // le tableau montre le choix ; rien n'est parti
    expect(a.compo.positions).toEqual(a.positions());
    expect(a.selecteur("destination").bouton.hasAttribute("data-vide")).toBe(false);
    expect(a.selecteur("via1").bouton.hasAttribute("data-vide")).toBe(true);
    expect(tauri.recues("afficher")).toEqual([]);
  });

  it("« Vérifier après » vaut aussi pour BINI, le bleu et le suivi : le service reçoit le délai, ou rien si c'est décoché", async () => {
    const app = await lancer();
    const dernier = () => (tauri.appels.filter((a) => a.cmd === "parametres").at(-1)?.args["parametres"] as { verification: number | null }).verification;
    app.pousserParametres();
    expect(dernier()).toBe(app.delai.valeur());
    app.verifier.click();
    expect(dernier()).toBeNull();
    app.verifier.click();
    expect(dernier()).toBe(app.delai.valeur());
  });

  it("l'apparition du suivi ne change ni l'ordre ni la place des trois actions", async () => {
    const app = await lancer();
    const actions = () => [...document.querySelectorAll(".commandes > .actions .actions-envoi button")].map((b) => b.textContent?.trim());
    const avant = actions();
    expect(avant).toEqual(["Mettre sur bleu", "Mettre un BINI", "Envoyer au tableau"]);
    app.affichage.suivi.bouton.click();
    await calme();
    expect(actions()).toEqual(avant);
  });
});

describe("tableau choisi", () => {
  it("installation existante : Sierre, sans question ni écriture", async () => {
    const app = await lancer();
    expect(panneau().vue.id).toBe("sierre-voie-3");
    expect(document.title).toContain("Sierre");
    expect(app.assistant.ouverte()).toBe(false);
    expect(tauri.recues("choisir_panneau", "enregistrer_preferences")).toEqual([]);
  });

  it("choisir : sélecteurs et en-tête suivent, le Rust enregistre le choix ; la composition de Sierre reste dans reglages.json", async () => {
    const app = await lancer({ simulateur: true });
    app.affichage.selecteur("destination").choisir(12);
    await app.choisirPanneau({ id: "valbourg-5", gare: "Valbourg", voie: "5", type: "P5(3)", textes: true });
    expect(document.title).toContain("Valbourg");
    expect(document.title).not.toContain("Sierre");
    expect([...app.affichage.selecteurs.keys()]).toEqual(vueValbourg().modules.map((m) => m.cle));
    expect(tauri.choisi).toEqual({ id: "valbourg-5", gare: "Valbourg", voie: "5", type: "P5(3)", textes: true });
    app.affichage.selecteur("destination").choisir(3);
    expect(app.reglagesActuels().composition["destination"]).toBe(12);
    expect(app.prefs.get<Record<string, unknown>>("panneau.compositions")["valbourg-5"]).toMatchObject({ destination: 3, heure: null });
    await app.choisirPanneau({ id: "sierre-voie-3", gare: "Sierre/Siders", voie: "3", type: "P5v(3)", textes: true });
    expect(app.affichage.selecteur("destination").position).toBe(12);
    await app.choisirPanneau({ id: "valbourg-5", gare: "Valbourg", voie: "5", type: "P5(3)", textes: true });
    expect(app.affichage.selecteur("destination").position).toBe(3);
  });

  it("diagnostic : le tableau d'aujourd'hui, pas celui du lancement", async () => {
    const app = await lancer();
    await app.choisirPanneau({ id: "valbourg-5", gare: "Valbourg", voie: "5", type: "P5(3)", textes: true });
    app.ouvrirParametres("apropos");
    [...document.querySelectorAll<HTMLButtonElement>("button")].find((b) => b.title.startsWith("Écrit un fichier texte"))?.click();
    await calme();
    const envoye = tauri.appels.find((a) => a.cmd === "exporter_diagnostic")?.args["preferences"] as Record<string, Record<string, unknown>> | undefined;
    expect(envoye?.["panneau"]?.["choisi"]).toMatchObject({ id: "valbourg-5", voie: "5" });
    expect(envoye?.["panneau"]?.["choisi_simulateur"]).toMatchObject({ id: "sierre-voie-3" });
  });

  it("introuvable : rien de Sierre à l'écran, envois grisés avec la raison, aucun choix à la place", async () => {
    const app = await lancer({}, (f) => {
      f.vue = { ...vueSierre(), bloque: { cle: "panneau.introuvable", params: { id: "valbourg-9" } } };
    });
    expect(visible(app.affichage.compo.element)).toBe(false);
    expect(document.title).toBe("FLAPFLAP — aucun tableau choisi");
    expect(document.querySelector(".tableau-introuvable")?.textContent).toContain("valbourg-9");
    tauri.changerEtat({ connecte: true, cible: "tableau", port: "COM3" });
    for (const b of [app.affichage.btAfficher, app.affichage.btBini, app.affichage.btEffacer]) {
      expect(b.disabled).toBe(true);
      expect(b.title).toContain("valbourg-9");
    }
    expect(tauri.recues("choisir_panneau")).toEqual([]);
  });

  it.each(["?", "choix-a-refaire"])("choix illisible (« %s ») : « aucun tableau choisi », sans identifiant interne", async (id) => {
    await lancer({}, (f) => {
      f.vue = { ...vueSierre(), bloque: { cle: "panneau.introuvable", params: { id } } };
    });
    expect(document.querySelector(".tableau-introuvable")?.textContent).toContain("Aucun tableau choisi");
    expect(document.body.textContent).not.toContain(`« ${id} »`);
    expect(document.body.textContent).not.toContain("choix-a-refaire");
  });

  it("ordre non prouvé : une question avant le premier envoi seulement ; BLEU jamais bloqué", async () => {
    const app = await lancer({}, (f) => {
      f.vue = vueValbourg();
    });
    tauri.changerEtat({ connecte: true, cible: "tableau", port: "COM3" });
    void app.afficher();
    await calme();
    const d = document.querySelector("dialog[open]");
    expect(d?.textContent).toContain("supposé");
    expect(d?.textContent).toContain("nombre de palettes");
    bouton("Annuler")?.click();
    await calme();
    expect(tauri.recues("afficher", "confirmer_ordre")).toEqual([]);
    app.affichage.btEffacer.click();
    expect(tauri.recues("effacer")).toEqual(["effacer"]);
    void app.bini();
    await calme();
    bouton("Envoyer quand même")?.click();
    await calme();
    expect(tauri.recues("confirmer_ordre", "bini")).toEqual(["confirmer_ordre", "bini"]);
    expect(app.prefs.get("panneau.ordres_confirmes")).toEqual(["valbourg-5-00000000000000e5"]);
    await app.afficher();
    expect(tauri.recues("afficher")).toEqual(["afficher"]);
  });

  it("sans textes, ordre prouvé : la question porte sur le nombre de palettes ; une disposition changée la repose", async () => {
    const app = await lancer({}, (f) => {
      f.vue = vueSansTextes("P3v(2)", { cle_ordre: "montclair-1-00000000000000a1" });
    });
    tauri.changerEtat({ connecte: true, cible: "tableau", port: "COM3" });
    expect(panneau().vue.ordre_prouve).toBe(true);
    void app.afficher();
    await calme();
    const d = document.querySelector("dialog[open]");
    expect(d?.querySelector("h2")?.textContent).toBe("Nombre de palettes non prouvé");
    expect(d?.textContent).toContain("nombre de palettes par module est supposé");
    expect(d?.textContent).not.toContain("l'ordre des modules dans le message est supposé");
    bouton("Envoyer quand même")?.click();
    await calme();
    expect(tauri.recues("confirmer_ordre", "afficher")).toEqual(["confirmer_ordre", "afficher"]);
    expect(app.prefs.get("panneau.ordres_confirmes")).toEqual(["montclair-1-00000000000000a1"]);
    // réimport avec une autre disposition : le Rust rend une autre clé, non acceptée
    tauri.vue = vueSansTextes("P3v(2)", { cle_ordre: "montclair-1-00000000000000a2" });
    await app.choisirPanneau({ id: "montclair-1", gare: "Montclair", voie: "1", type: "P3v(2)", textes: false });
    void app.afficher();
    await calme();
    expect(document.querySelector("dialog[open] h2")?.textContent).toBe("Nombre de palettes non prouvé");
    bouton("Annuler")?.click();
    await calme();
    expect(app.prefs.get("panneau.ordres_confirmes")).toEqual(["montclair-1-00000000000000a1"]);
  });

  it("sans textes : BINI et « Comme en gare » grisés, chacun avec sa raison", async () => {
    const app = await lancer({}, (f) => {
      f.vue = vueSansTextes("P3v(2)");
    });
    tauri.changerEtat({ connecte: true, cible: "tableau", port: "COM3" });
    expect(app.affichage.btBini.title).toContain("Textes des palettes inconnus");
    expect(app.affichage.suivi.bouton.title).toContain("Textes des palettes inconnus");
    expect(app.affichage.btMaintenant.disabled).toBe(true);
    expect(app.affichage.btAfficher.disabled).toBe(false);
  });
});

describe("BINI, « Au tableau » et palettes obsolètes à la main", () => {
  it("BINI envoie sans toucher à la composition ; « Au tableau » dit la différence", async () => {
    const app = await lancer();
    tauri.changerEtat({ connecte: true, cible: "tableau", port: "COM3" });
    app.affichage.selecteur("destination").choisir(12);
    const avant = app.affichage.positions();
    app.affichage.btBini.click();
    await calme();
    expect(tauri.recues("bini")).toEqual(["bini"]);
    expect(app.affichage.positions()).toEqual(avant);
    const bini = vueSierre().modules.map((m) => vueSierre().bini_palettes.find((v) => v.module === m.cle)?.position ?? m.neutre);
    tauri.emettre("envoye", { genre: "bini", suivi: false, positions: bini });
    const texte = () => app.affichage.suivi.element.textContent?.replace(/\s/g, " ");
    expect(texte()).toContain("Au tableau : Via 2 : Ne montez pas · Destination : svpl.");
    tauri.emettre("envoye", { genre: "affichage", suivi: false, positions: avant });
    expect(texte()).not.toContain("Au tableau");
  });

  it("palette BINI rendue obsolète : bouton grisé par `raison_bini`, préférence enregistrée, puis retour", async () => {
    const app = await lancer();
    tauri.changerEtat({ connecte: true, cible: "tableau", port: "COM3" });
    await app.changerObsolete("destination", 1);
    expect(panneau().vue.bini).toBe(true);
    expect(app.affichage.btBini.disabled).toBe(true);
    expect(app.affichage.btBini.title).toContain("BINI impossible");
    expect(app.affichage.suivi.caseBini.disabled).toBe(true);
    expect(app.prefs.get("panneau.obsoletes_perso")).toEqual({ "sierre-voie-3": { destination: { "1": true } } });
    // une palette déjà changée revient à l'état d'origine
    await app.changerObsolete("destination", 1);
    expect(app.affichage.btBini.disabled).toBe(false);
    expect(app.prefs.get("panneau.obsoletes_perso")).toEqual({});
    expect(tauri.recues("afficher", "bini", "effacer")).toEqual([]);
  });
});

describe("« Comme en gare » suit l'événement du Rust", () => {
  const texte = (app: App) => (app.affichage.suivi.element.textContent ?? "").replace(/\s/g, " ");

  it("arrêté par le Rust (mise à jour, commande manuelle) : bouton, bandeau et aperçu suivent", async () => {
    const app = await lancer();
    const s = app.affichage.suivi;
    tauri.emettre("gare", suivi());
    expect(s.bouton.textContent).toContain("Arrêter le suivi");
    expect(texte(app)).toContain("RZ 12, 14:32, Montclair");
    expect(texte(app)).toContain("retard 3 min");
    expect(texte(app)).toContain("ce n'est pas une copie");
    tauri.emettre("gare", { ...suivi(), actif: false, phase: "arret", train: null, positions: null, message: { cle: "gare.arrete_manuel" } });
    expect(s.bouton.textContent).toContain("Comme en gare");
    expect(texte(app)).toContain("une commande manuelle l'emporte");
    app.affichage.selecteur("destination").choisir(12);
    expect(texte(app)).not.toContain("une commande manuelle");
  });

  it("connecter pendant le suivi ne l'arrête pas", async () => {
    const app = await lancer();
    tauri.emettre("gare", suivi({ envoye: false }));
    expect(texte(app)).toContain("Tableau non connecté : le train n'est montré qu'à l'écran.");
    tauri.changerEtat({ connecte: true, cible: "tableau", port: "COM3" });
    expect(tauri.recues("gare_arreter")).toEqual([]);
    expect(app.affichage.suivi.bouton.textContent).toContain("Arrêter le suivi");
  });

  it("« envoye » faux : la vraie raison, pas toujours « non connecté »", async () => {
    const app = await lancer();
    tauri.changerEtat({ connecte: true, cible: "modules", port: "COM3" });
    tauri.emettre("gare", suivi({ envoye: false }));
    expect(texte(app)).toContain("bus des modules");
    expect(texte(app)).not.toContain("non connecté");
    tauri.changerEtat({ connecte: true, cible: "tableau" });
    expect(texte(app)).toContain("Pas encore envoyé");
    tauri.emettre("gare", suivi({ envoye: false, message: { cle: "panneau.ordre_a_confirmer" } }));
    expect(texte(app)).toContain("Ordre des modules non prouvé");
    expect(texte(app)).not.toContain("Pas encore envoyé");
    tauri.emettre("gare", suivi());
    expect(texte(app)).not.toContain("Pas encore envoyé");
  });

  it("retard : null n'est pas « à l'heure »", async () => {
    const app = await lancer();
    tauri.emettre("gare", suivi({ train: { ...TRAIN, retard: null } }));
    expect(texte(app)).toContain("pas de temps réel");
    tauri.emettre("gare", suivi({ train: { ...TRAIN, retard: 0 } }));
    expect(texte(app)).toContain("à l'heure");
    tauri.emettre("gare", suivi({ train: { ...TRAIN, retard: 2 } }));
    expect(texte(app)).toContain("retard 2 min (affiché dès 3 min)");
    tauri.emettre("gare", suivi({ train: { ...TRAIN, retard: 3 } }));
    expect(texte(app)).toContain("retard 3 min");
    expect(texte(app)).not.toContain("affiché dès");
    tauri.emettre("gare", suivi({ train: { ...TRAIN, retard: null, supprime: true, voie: "2", voie_prevue: "3" } }));
    expect(texte(app)).toContain("supprimé");
    expect(texte(app)).toContain("voie 2 au lieu de 3");
  });

  it("manques et obsolètes employées sont dits", async () => {
    const app = await lancer();
    tauri.emettre("gare", suivi({ manques: [{ cle: "gare.sans_palette", params: { module: { cle: "module.destination" }, texte: "Montclair" } }], obsoletes: [{ module: "destination", position: 1 }] }));
    expect(texte(app)).toContain("pas de palette « Montclair »");
    expect(texte(app)).toContain("Palettes obsolètes employées, faute d'autre : Destination : svpl.");
  });

  it("case « BINI automatique » : la préférence, le Rust et les Paramètres ensemble", async () => {
    const app = await lancer();
    tauri.emettre("gare", suivi());
    const c = app.affichage.suivi.caseBini;
    expect(c.checked).toBe(true);
    c.click();
    await calme();
    expect(app.prefs.get("gare.bini_terminus")).toBe(false);
    expect(tauri.appels.filter((a) => a.cmd === "gare_regler").map((a) => a.args)).toEqual([{ biniTerminus: false }]);
  });

  it("positions d'un autre tableau : jamais dessinées", async () => {
    const app = await lancer();
    tauri.emettre("gare", suivi({ positions: [1, 2, 3] }));
    expect(app.affichage.compo.positions).toEqual(app.affichage.positions());
  });
});

describe("isolement des tests", () => {
  it("un enregistrement en attente reste dans son application", async () => {
    const avant = await lancer();
    avant.prefs.set("journal.lignes_max", 2000);
    const ancien = tauri;
    await lancer();
    await new Promise((r) => setTimeout(r, 700));
    expect(ancien.recues("enregistrer_preferences")).toEqual(["enregistrer_preferences"]);
    expect(tauri.recues("enregistrer_preferences")).toEqual([]);
  });
});

describe("« Relu » ne parle que du dernier envoi", () => {
  const BLEU = () => vueSierre().modules.map((x) => x.neutre);
  const AUTRE = () => BLEU().map((x, i) => (i === 7 ? 12 : x));
  const envoyer = (positions: number[], genre = "affichage", parSuivi = false) => tauri.emettre("envoye", { genre, suivi: parSuivi, positions });
  const etat = () => document.querySelector<HTMLElement>(".etat-relu");
  async function enRelecture(): Promise<App> {
    const app = await lancer();
    app.liaisons.relecture.checked = true;
    app.changerLiaison(false);
    tauri.changerEtat({ connecte: true, cible: "tableau", port: "COM3" });
    return app;
  }

  it("nouvel envoi : ni « identique » ni « écart » avant sa propre relecture", async () => {
    const app = await enRelecture();
    envoyer(AUTRE());
    tauri.emettre("relu", AUTRE());
    expect(etat()?.dataset["etat"]).toBe("identique");
    for (const [positions, genre, parSuivi] of [[BLEU(), "bleu", false], [AUTRE(), "affichage", false], [BLEU(), "bini", false], [AUTRE(), "affichage", true]] as const) {
      envoyer([...positions], genre, parSuivi);
      expect(etat()?.dataset["etat"], genre).toBe("attente");
      // écrit une seule fois, à la place du dessin relu, et jamais annoncé
      const dits = [...document.querySelectorAll("body *")].filter((x) => !x.children.length && x.textContent?.includes("Pas encore relu"));
      expect(dits).toHaveLength(1);
      expect(dits[0]?.closest(".attente")?.closest("section")).toBe(app.affichage.relu.element.closest("section"));
      expect(dits[0]?.closest("[role=status], [role=alert]")).toBeNull();
      expect(app.affichage.relu.element.hidden).toBe(true);
    }
    tauri.emettre("relu", BLEU());
    expect(etat()?.dataset["etat"]).toBe("ecart");
    // coupé à deux lignes par le style : la liste entière est au survol
    expect(etat()?.title).toBe(etat()?.textContent);
    expect(etat()?.title).toContain("Destination");
    tauri.emettre("relu", AUTRE());
    expect(etat()?.dataset["etat"]).toBe("identique");
    expect(etat()?.title).toBe("");
  });

  it("déconnecté : l'ancienne lecture n'est pas comparée à la composition", async () => {
    const app = await enRelecture();
    envoyer(AUTRE());
    tauri.emettre("relu", AUTRE());
    tauri.changerEtat({ connecte: false, cible: null, port: null });
    expect(etat()?.dataset["etat"]).toBe("attente");
    expect(app.affichage.relu.canvas.getAttribute("aria-label")).toContain("inconnu");
  });
});

describe("textes vrais pendant « Comme en gare »", () => {
  const texte = (app: App) => (app.affichage.suivi.element.textContent ?? "").replace(/\s/g, " ");
  const PORT_SEUL = "Ne change pas ce que montre le tableau";
  const TRAIN_PART = "envoie aussitôt le train suivi";

  it("« Connecter » et « Reconnecter » annoncent l'envoi du train, sauf vers les modules", async () => {
    const app = await lancer();
    const { btConnecter, btAction } = app;
    expect(btConnecter.title).toContain(PORT_SEUL);
    tauri.emettre("gare", suivi({ envoye: false }));
    expect(btConnecter.title).toContain(TRAIN_PART);
    expect(btConnecter.title).not.toContain(PORT_SEUL);
    expect(texte(app)).toContain("Il partira à la connexion.");
    app.montrerVue("modules");
    expect(btConnecter.title).toContain(PORT_SEUL);
    app.montrerVue("affichage");
    app.log({ cle: "service.liaison_perdue", params: {} }, "erreur");
    expect(btAction.textContent).toBe("Reconnecter");
    expect(btAction.title).toContain(TRAIN_PART);
    tauri.emettre("gare", { actif: false, phase: "arret" });
    expect(btConnecter.title).toContain(PORT_SEUL);
    expect(btAction.title).toContain("Rouvre le même port");
  });

  it("assistant : le test arrête le suivi avant d'ouvrir le port, et le dit", async () => {
    const app = await lancer();
    app.affichage.suivi.bouton.click();
    await calme();
    app.ouvrirAssistant("connexion");
    await calme();
    expect(app.assistant.element.textContent?.replace(/\s/g, " ")).toContain("« Comme en gare » est arrêté avant le test");
    document.querySelector<HTMLButtonElement>("#assistant-tester")?.click();
    await calme();
    expect(tauri.recues("gare_demarrer", "gare_arreter", "connecter")).toEqual(["gare_demarrer", "gare_arreter", "connecter"]);
  });

  it("assistant : si le suivi ne s'arrête pas, le port reste fermé", async () => {
    const app = await lancer();
    tauri.emettre("gare", suivi({ envoye: false }));
    tauri.refus["gare_arreter"] = { cle: "gare.erreur.indisponible" };
    app.ouvrirAssistant("connexion");
    document.querySelector<HTMLButtonElement>("#assistant-tester")?.click();
    await calme();
    expect(tauri.recues("connecter")).toEqual([]);
    expect(app.assistant.element.querySelector(".statut-test")?.textContent).not.toBe("");
  });

  it("palettes obsolètes : la description dit l'exception", async () => {
    const app = await lancer();
    app.liste.ouvrir(app.affichage.selecteur("destination"), "");
    const cases = [...app.liste.element.querySelectorAll<HTMLElement>(".case-obsolete")].map((x) => x.title || (x.querySelector<HTMLElement>("[title]")?.title ?? ""));
    expect(cases.length).toBeGreaterThan(5);
    for (const x of cases) expect(x.replace(/\s/g, " ")).toContain("sauf pendant « Comme en gare »");
    fermerCalque();
    await app.changerObsolete("destination", 4);
    app.ouvrirParametres("disposition");
    expect(bouton("Rétablir l'état d'origine")?.title.replace(/\s/g, " ")).toContain("sauf pendant « Comme en gare »");
  });
});

describe("changer de tableau pendant l'aperçu « Comme en gare »", () => {
  const MONTCLAIR = { id: "montclair-1", gare: "Montclair", voie: "1", type: "P3v(2)", textes: false };

  it("train avec une palette obsolète : le choix va au bout, l'ancien train disparaît", async () => {
    const app = await lancer();
    const ancien = suivi({ envoye: false, obsoletes: [{ module: "via1", position: 15 }] }) as EtatGare;
    tauri.gare = ancien;
    tauri.emettre("gare", ancien);
    await app.choisirPanneau(MONTCLAIR);
    expect(panneau().vue.id).toBe("montclair-1");
    expect(document.title).toContain("Montclair");
    expect([...app.affichage.selecteurs.keys()]).toEqual(panneau().modules.map((x) => x.cle));
    expect(app.affichage.suivi.etat.actif).toBe(false);
    // une seule ligne : celle du Rust
    expect(app.journal.contenu().replace(/\s/g, " ").match(/Tableau choisi : Montclair, voie 1\./g)).toHaveLength(1);
    // un dernier événement de l'ancien suivi n'interrompt rien non plus
    expect(() => tauri.emettre("gare", ancien)).not.toThrow();
    expect(app.affichage.compo.positions).toEqual(app.affichage.positions());
  });

  it("après un échec d'affichage, un autre choix reste possible ; une panne du suivi ne l'interrompt pas", async () => {
    const app = await lancer();
    const dessiner = vi.spyOn(app.affichage, "changerPanneau").mockImplementation(() => {
      throw new Error("dessin impossible");
    });
    await expect(app.choisirPanneau(MONTCLAIR)).rejects.toThrow("dessin impossible");
    expect(tauri.choisi?.id).toBe("montclair-1");
    dessiner.mockRestore();
    tauri.refus["gare_etat"] = { cle: "gare.erreur.indisponible" };
    await app.choisirPanneau({ id: "valbourg-5", gare: "Valbourg", voie: "5", type: "P5(3)", textes: true });
    expect(document.title).toContain("Valbourg");
    expect([...app.affichage.selecteurs.keys()]).toEqual(vueValbourg().modules.map((x) => x.cle));
  });
});

describe("« Annuler les modifications » dit ce qu'il remet", () => {
  it("remet les préférences ; ni la gare, ni les palettes, ni la connexion, et n'envoie rien", async () => {
    const app = await lancer();
    app.ouvrirParametres("general");
    app.prefs.set("apparence.taille_texte", 110);
    app.prefs.set("gare.bini_terminus", false);
    app.prefs.set("avance.mode_developpeur", true);
    app.adresse.definir(33);
    app.maintenir.checked = true;
    app.liaisons.relecture.checked = true;
    app.changerLiaison(false);
    await app.changerObsolete("destination", 4);
    await app.choisirPanneau({ id: "valbourg-5", gare: "Valbourg", voie: "5", type: "P5(3)", textes: true });
    const appels = tauri.appels.length;
    bouton("Annuler les modifications")?.click();
    await calme();
    // remis
    expect([app.prefs.get("apparence.taille_texte"), app.prefs.get("gare.bini_terminus"), app.prefs.get("avance.mode_developpeur")]).toEqual([100, true, false]);
    // pas remis
    expect([app.adresse.valeur(), app.maintenir.checked, app.liaisons.relecture.checked, panneau().vue.id]).toEqual([33, true, true, "valbourg-5"]);
    expect(app.prefs.get("panneau.obsoletes_perso")).toEqual({ "sierre-voie-3": { destination: { "4": false } } });
    const envois = ["afficher", "bini", "effacer", "gare_demarrer", "connecter", "parametres", "choisir_panneau", "retablir_obsoletes"];
    expect(tauri.appels.slice(appels).filter((a) => envois.includes(a.cmd))).toEqual([]);
    const dits = [document.querySelector(".retour-parametres")?.textContent ?? "", bouton("Annuler les modifications")?.title ?? ""];
    for (const x of dits.map((d) => d.replace(/\s/g, " "))) {
      for (const mot of ["langue", "apparence", "accessibilité", "disposition", "BINI automatique", "journal", "mises à jour", "mode développeur"]) expect(x).toContain(mot);
      for (const mot of ["gare", "palettes marquées à la main", "connexion"]) expect(x).toContain(mot);
      expect(x).not.toContain("Remet tout");
    }
  });
});

describe("bandeau du suivi : horloge, heure et annonces", () => {
  const HORLOGE = { cle: "gare.horloge", params: { minutes: "13" } };
  const el = (app: App) => app.affichage.suivi.element;
  const texte = (app: App) => (el(app).textContent ?? "").replace(/\s/g, " ");

  it("horloge fausse : une alerte à part, avec le message, sans que l'un cache l'autre", async () => {
    const app = await lancer();
    tauri.emettre("gare", suivi({ horloge: HORLOGE, message: { cle: "panneau.ordre_a_confirmer" }, envoye: false }));
    expect(texte(app)).toContain("L'horloge du PC est fausse de 13 min");
    expect(texte(app)).toContain("Ordre des modules non prouvé");
    const alerte = el(app).querySelector('[role="alert"]');
    expect(alerte?.textContent).toContain("horloge du PC");
    expect(alerte?.textContent).not.toContain("Ordre des modules");
    // hors ligne sans train : le message est la ligne principale
    tauri.emettre("gare", suivi({ horloge: HORLOGE, phase: "hors_ligne", train: null, message: { cle: "gare.erreur.sans_reponse" } }));
    expect(texte(app)).toContain("aucune réponse du serveur");
    expect(texte(app)).toContain("L'horloge du PC est fausse");
    tauri.emettre("gare", suivi());
    expect(texte(app)).not.toContain("horloge");
    tauri.emettre("gare", suivi({ horloge: HORLOGE }));
    tauri.emettre("gare", { actif: false, phase: "arret" });
    expect(texte(app)).not.toContain("horloge");
  });

  it("« Mis à jour à … » : heure suisse, hors de la zone annoncée", async () => {
    const app = await lancer();
    const a = (ms: number) => tauri.emettre("gare", suivi({ derniere: ms }));
    a(Date.UTC(2026, 11, 28, 13, 31)); // hiver : + 1 h
    expect(texte(app)).toContain("Mis à jour à 14:31");
    a(Date.UTC(2026, 6, 1, 22, 5)); // été : + 2 h
    expect(texte(app)).toContain("Mis à jour à 00:05");
    const annonce = el(app).querySelector('.annonce');
    expect(annonce?.textContent).toContain("RZ 12");
    expect(annonce?.textContent).not.toContain("Mis à jour");
    const vus: MutationRecord[] = [];
    const o = new MutationObserver((l) => vus.push(...l));
    if (annonce) o.observe(annonce, { childList: true, subtree: true, characterData: true });
    for (let i = 1; i <= 5; i++) a(Date.UTC(2026, 6, 1, 22, 5 + i));
    await calme();
    vus.push(...o.takeRecords());
    o.disconnect();
    expect(texte(app)).toContain("Mis à jour à 00:10");
    expect(vus).toHaveLength(0);
  });

  it("pendant le suivi, le tableau montre le train et se ferme ; la composition revient à l'arrêt", async () => {
    const app = await lancer({ simulateur: true });
    const a = app.affichage;
    const { canvas, element } = a.compo;
    const cases = element.querySelector<HTMLElement>(".modules-compo") as HTMLElement;
    a.selecteur("destination").choisir(12);
    await calme();
    const composee = a.positions();
    tauri.changerEtat({ connecte: true, cible: "tableau", port: "COM3" });
    expect(canvas.getAttribute("aria-hidden")).toBe("true");
    a.selecteur("via1").bouton.click();
    expect(app.liste.ouvert()).toBe(true);
    const train = suivi().positions?.map((_, i) => i + 1) ?? [];
    tauri.emettre("gare", suivi({ positions: train }));
    await calme();
    // liste ouverte juste avant : refermée ; le dessin se lit à la place des cases
    expect(app.liste.ouvert()).toBe(false);
    expect(visible(cases)).toBe(false);
    expect(canvas.hasAttribute("aria-hidden")).toBe(false);
    expect(canvas.getAttribute("aria-label")).toMatch(/^Comme en gare/);
    expect(a.compo.positions).toEqual(train);
    // la trame des détails techniques est celle du train
    expect(tauri.appels.filter((x) => x.cmd === "composer").at(-1)?.args["positions"]).toEqual(train);
    // ni envoi ni heure ; le bleu et BINI restent possibles
    for (const b of [a.btAfficher, a.btMaintenant]) {
      expect(b.disabled).toBe(true);
      expect(b.title).toContain("Arrête le suivi");
    }
    for (const b of [a.btEffacer, a.btBini]) expect(b.disabled).toBe(false);
    app.executer("envoyer");
    await calme();
    expect(tauri.recues("afficher")).toEqual([]);
    // la composition n'a pas bougé, ni à l'écran ni dans ce qui s'enregistre
    expect(a.positions()).toEqual(composee);
    expect(app.reglagesActuels().composition["destination"]).toBe(12);
    // train pas encore connu : le tableau est au bleu, il ne montre pas la composition
    tauri.emettre("gare", suivi({ phase: "chargement", train: null, positions: null }));
    expect(a.compo.positions).toEqual(vueSierre().modules.map((x) => x.neutre));
    app.prefs.set("general.langue", "de");
    await calme();
    expect(canvas.getAttribute("aria-label")).toMatch(/^Wie im Bahnhof/);
    tauri.emettre("gare", { actif: false, phase: "arret" });
    await calme();
    expect(a.compo.positions).toEqual(composee);
    expect(visible(cases)).toBe(true);
    expect(canvas.getAttribute("aria-hidden")).toBe("true");
    for (const b of [a.btAfficher, a.btMaintenant]) expect(b.disabled).toBe(false);
  });
});

describe("la raison d'un bouton grisé se lit aussi à l'écran", () => {
  const texte = (app: App) => (app.affichage.suivi.element.textContent ?? "").replace(/\s/g, " ");

  it("BINI : palette rendue obsolète à la main", async () => {
    const app = await lancer();
    expect(texte(app)).not.toContain("BINI impossible");
    await app.changerObsolete("destination", 1);
    expect(texte(app)).toContain("BINI impossible : palette marquée obsolète par toi");
    // pendant le suivi, le Rust dit la même chose : pas deux fois
    tauri.emettre("gare", suivi({ message: { cle: "affichage.bini_obsolete", params: { textes: "svpl." } } }));
    expect(texte(app).split("BINI impossible")).toHaveLength(2);
    await app.changerObsolete("destination", 1);
    tauri.emettre("gare", suivi());
    expect(texte(app)).not.toContain("BINI impossible");
  });

  it("tableau sans textes : une seule phrase pour BINI, « Comme en gare » et l'heure", async () => {
    const app = await lancer({}, (f) => {
      f.vue = vueSansTextes("P3v(2)");
    });
    const phrase = "Textes des palettes inconnus pour ce tableau : ni BINI, ni « Comme en gare », ni heure réelle.";
    expect(texte(app)).toContain(phrase);
    expect(texte(app).split("Textes des palettes inconnus")).toHaveLength(2);
    app.prefs.set("general.langue", "it");
    await calme();
    expect(texte(app)).toContain("Testi delle palette sconosciuti");
  });

  it("gare absente de l'horaire : la raison de « Comme en gare »", async () => {
    const app = await lancer({}, (f) => {
      f.vue = vueValbourg({ id_api: null });
    });
    expect(texte(app)).toContain("Gare absente de l'horaire en ligne");
  });
});

describe("un deuxième clic ne compte pas", () => {
  const double = (b: HTMLElement) => {
    b.dispatchEvent(new MouseEvent("click", { bubbles: true, detail: 1 }));
    b.dispatchEvent(new MouseEvent("click", { bubbles: true, detail: 2 }));
  };

  it("« Comme en gare » : démarre une fois et ne s'arrête pas aussitôt", async () => {
    const app = await lancer();
    const b = app.affichage.suivi.bouton;
    b.dispatchEvent(new MouseEvent("click", { bubbles: true, detail: 1 }));
    await calme();
    // le Rust a déjà répondu : le bouton dit « Arrêter le suivi »
    b.dispatchEvent(new MouseEvent("click", { bubbles: true, detail: 2 }));
    await calme();
    expect(tauri.recues("gare_demarrer", "gare_arreter")).toEqual(["gare_demarrer"]);
    b.dispatchEvent(new MouseEvent("click", { bubbles: true, detail: 1 }));
    await calme();
    expect(tauri.recues("gare_demarrer", "gare_arreter")).toEqual(["gare_demarrer", "gare_arreter"]);
  });

  it("deux activations au clavier avant la réponse : une seule commande", async () => {
    const app = await lancer();
    tauri.changerEtat({ connecte: true, cible: "tableau", port: "COM3" });
    const a = app.affichage;
    for (const [b, commande] of [[a.btAfficher, "afficher"], [a.btBini, "bini"], [a.btEffacer, "effacer"], [a.suivi.bouton, "gare_demarrer"]] as const) {
      b.click();
      b.click();
      await calme();
      expect(tauri.recues(commande), commande).toEqual([commande]);
      double(b);
      await calme();
    }
    // fini : un nouvel envoi repart
    expect(tauri.recues("afficher")).toHaveLength(2);
  });

  it("ordre non prouvé : jamais deux questions l'une sur l'autre", async () => {
    const app = await lancer({}, (f) => {
      f.vue = vueValbourg({ id_api: 8500001 });
    });
    tauri.changerEtat({ connecte: true, cible: "tableau", port: "COM3" });
    app.affichage.btAfficher.click();
    app.affichage.suivi.bouton.click();
    app.affichage.btBini.click();
    await calme();
    expect(document.querySelectorAll("dialog[open]")).toHaveLength(1);
  });
});

describe("accord sur l'ordre et préférences refusées", () => {
  const VALBOURG = (f: FauxTauri) => {
    f.vue = vueValbourg({ id_api: 8500001 });
  };

  it("« Comme en gare » sans connexion : la question ne parle pas d'un envoi immédiat", async () => {
    const app = await lancer({}, VALBOURG);
    app.affichage.suivi.bouton.click();
    await calme();
    const d = document.querySelector("dialog[open]");
    expect(bouton("Envoyer quand même")).toBeUndefined();
    expect(d?.textContent?.replace(/\s/g, " ")).toContain("Rien ne part maintenant : ton accord vaut pour les envois à venir.");
    const ok = bouton("Accepter");
    expect(ok?.title).not.toContain("Envoie maintenant");
    ok?.click();
    await calme();
    expect(tauri.recues("confirmer_ordre", "gare_demarrer")).toEqual(["confirmer_ordre", "gare_demarrer"]);
  });

  it("le Rust refuse l'accord : dit au journal, rien n'est envoyé ni retenu", async () => {
    const app = await lancer({}, VALBOURG);
    tauri.changerEtat({ connecte: true, cible: "tableau", port: "COM3" });
    tauri.refus["confirmer_ordre"] = { cle: "gare.erreur.indisponible" };
    app.affichage.btAfficher.click();
    await calme();
    bouton("Envoyer quand même")?.click();
    await calme();
    expect(tauri.recues("afficher")).toEqual([]);
    expect(panneau().vue.ordre_confirme).toBe(false);
    expect(app.prefs.get("panneau.ordres_confirmes")).toEqual([]);
    expect(app.journal.contenu()).toContain(traduireMessage({ cle: "gare.erreur.indisponible" }));
  });

  it("préférence refusée : l'accord qui ne sera pas retenu est dit au journal", async () => {
    const app = await lancer({}, (f) => {
      f.vue = vueValbourg({ cle_ordre: "sans-empreinte" });
    });
    tauri.changerEtat({ connecte: true, cible: "tableau", port: "COM3" });
    app.affichage.btAfficher.click();
    await calme();
    bouton("Envoyer quand même")?.click();
    await calme();
    expect(tauri.recues("afficher")).toEqual(["afficher"]);
    expect(app.journal.contenu()).toContain("panneau.ordres_confirmes");
  });
});

describe("Paramètres : ce que chaque bouton change vraiment", () => {
  it("import : la description cite aussi l'adresse, la liaison, le délai et « Maintenir l'affichage »", async () => {
    await lancer();
    const b = [...document.querySelectorAll<HTMLButtonElement>("button")].find((x) => x.textContent?.trim() === "Importer les paramètres…" || x.title.startsWith("Remplace les préférences"));
    for (const mot of ["adresse", "liaison", "délai", "Maintenir l'affichage"]) expect(b?.title).toContain(mot);
  });

  it("mot de la plaque choisi, connecté : gardé pour la gare, rien d'envoyé ; « Annuler les modifications » le retire", async () => {
    const app = await lancer();
    tauri.changerEtat({ connecte: true, cible: "tableau", port: "COM3" });
    app.ouvrirParametres("panneau");
    await calme();
    const avant = tauri.appels.length;
    const liste = app.choixTableau.element.querySelector<HTMLSelectElement>('select[id$="-mot"]');
    if (!liste) throw new Error("liste des mots absente");
    liste.value = "Gleis/Voie";
    liste.dispatchEvent(new Event("change"));
    expect(app.prefs.get("panneau.mots_voie")).toEqual({ "Sierre/Siders": "Gleis/Voie" });
    expect(panneau().motVoie).toBe("Gleis/Voie");
    await calme();
    expect(tauri.appels.slice(avant).map((a) => a.cmd)).toEqual([]);
    bouton("Annuler les modifications")?.click();
    expect(app.prefs.get("panneau.mots_voie")).toEqual({});
    expect([panneau().motVoie, liste.selectedIndex]).toEqual(["Voie", 0]);
  });

  it("« Réinitialiser la section » dans Gare et tableau : « BINI automatique » et le mot des plaques", async () => {
    const app = await lancer();
    app.prefs.set("gare.bini_terminus", false);
    app.prefs.set("panneau.mots_voie", { "Sierre/Siders": "Gleis" });
    app.ouvrirParametres("panneau");
    const b = bouton("Réinitialiser la section");
    expect(b?.title).toContain("BINI automatique au terminus");
    expect(b?.title).toContain("La gare et le tableau ne changent pas");
    b?.click();
    await calme();
    expect(app.prefs.get("gare.bini_terminus")).toBe(true);
    expect(panneau().motVoie).toBe("Voie");
    expect(tauri.recues("choisir_panneau")).toEqual([]);
    app.ouvrirParametres("general");
    expect(bouton("Réinitialiser la section")?.title).not.toContain("BINI");
  });

  it("Confidentialité : les fichiers écrits par la programmation des modules sont cités", async () => {
    const app = await lancer();
    app.ouvrirParametres("confidentialite");
    const texte = document.querySelector('.section-parametres[data-section="confidentialite"]')?.textContent ?? "";
    expect(texte).toContain("Palinc.log");
    expect(texte).toContain("modules-lus.txt");
    expect(texte).toContain("sauvegarde-module-….txt");
  });
});

describe("durée de l'affichage et veille du tableau", () => {
  const ligne = (cle: string) => document.querySelector<HTMLElement>(`.ligne-parametre[data-cle="${cle}"]`) as HTMLElement;
  const choix = (cle: string, valeur: string) => ligne(cle).querySelector<HTMLButtonElement>(`[data-valeur="${valeur}"]`) as HTMLButtonElement;
  const cocher = (app: App, oui: boolean) => {
    app.maintenir.checked = oui;
    app.maintenir.dispatchEvent(new Event("change"));
  };
  const envoyes = () => tauri.appels.filter((x) => x.cmd === "parametres").map((x) => x.args["parametres"] as Record<string, unknown>);
  const derniers = () => envoyes().at(-1);
  const bandeau = () => (document.querySelector(".veille-tableau")?.textContent ?? "").replace(/\s/g, " ");
  const DANS_10_MIN = () => new Date(2026, 11, 28, 14, 45).getTime();

  afterEach(() => vi.useRealTimers());

  it("au démarrage, les vraies valeurs dès le premier envoi : le compte ne repart pas", async () => {
    const d = new FauxTauri().demarrage();
    await lancer({ reglages: { ...d.reglages, maintenir: true }, preferences: { ...d.preferences, affichage: { duree_min: 45, veille: "bini" } } });
    expect(envoyes().length).toBeGreaterThan(0);
    for (const x of envoyes()) expect(x).toMatchObject({ maintenir: true, duree_min: 45, veille: "bini" });
  });

  it("chaque réglage n'est visible que si celui dont il dépend est actif", async () => {
    const app = await lancer();
    app.ouvrirParametres("connexion");
    const etat = () => [ligne("affichage.duree_min").hidden, ligne("affichage.veille").hidden];
    expect(etat()).toEqual([true, true]);
    cocher(app, true);
    expect(etat()).toEqual([false, true]);
    expect(document.querySelector("#duree-affichage")?.closest("[hidden]")).not.toBeNull();
    choix("affichage.duree_min", "limitee").click();
    expect(app.prefs.get("affichage.duree_min")).toBe(30);
    expect(etat()).toEqual([false, false]);
    expect(document.querySelector("#duree-affichage")?.closest("[hidden]")).toBeNull();
    expect(derniers()).toMatchObject({ maintenir: true, duree_min: 30, veille: "bleu" });
    choix("affichage.veille", "bini").click();
    expect(derniers()).toMatchObject({ duree_min: 30, veille: "bini" });
    cocher(app, false);
    expect(etat()).toEqual([true, true]);
    // rien n'est perdu : le réglage revient avec la case
    expect(app.prefs.get("affichage.duree_min")).toBe(30);
    cocher(app, true);
    choix("affichage.duree_min", "sans_limite").click();
    expect(etat()).toEqual([false, true]);
    expect(derniers()).toMatchObject({ duree_min: 0 });
  });

  it("le nombre part à la sortie du champ, jamais pendant la saisie, et reste entre 1 et 1440", async () => {
    const app = await lancer();
    cocher(app, true);
    app.prefs.set("affichage.duree_min", 30);
    const champ = document.querySelector<HTMLInputElement>("#duree-affichage") as HTMLInputElement;
    const avant = envoyes().length;
    champ.value = "1";
    champ.dispatchEvent(new Event("input"));
    expect(envoyes()).toHaveLength(avant);
    champ.value = "120";
    champ.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter" }));
    expect(derniers()).toMatchObject({ duree_min: 120 });
    for (const [tape, garde] of [["9999", 1440], ["0", 1], ["abc", 30]] as const) {
      champ.value = tape;
      champ.dispatchEvent(new Event("blur"));
      expect([app.prefs.get("affichage.duree_min"), champ.value]).toEqual([garde, String(garde)]);
    }
    // « Sans limite », puis « Limitée » : le dernier nombre revient
    app.prefs.set("affichage.duree_min", 75);
    choix("affichage.duree_min", "sans_limite").click();
    choix("affichage.duree_min", "limitee").click();
    expect(app.prefs.get("affichage.duree_min")).toBe(75);
  });

  it("BINI impossible avec ce tableau : grisé, dit pourquoi et ce qui viendra ; le choix n'est pas perdu", async () => {
    const app = await lancer();
    cocher(app, true);
    app.prefs.set("affichage.duree_min", 30);
    app.prefs.set("affichage.veille", "bini");
    await app.changerObsolete("destination", 1);
    const bini = choix("affichage.veille", "bini");
    expect(bini.disabled).toBe(true);
    expect(bini.title).toContain("BINI impossible");
    expect(ligne("affichage.veille").textContent).toContain("Veille au BLEU à la place.");
    expect(app.prefs.get("affichage.veille")).toBe("bini");
    // au clavier, la ligne reste atteignable et les flèches vont à BLEU
    expect(choix("affichage.veille", "bleu").tabIndex).toBe(0);
    choix("affichage.veille", "bleu").dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft" }));
    expect(app.prefs.get("affichage.veille")).toBe("bleu");
    choix("affichage.veille", "bleu").dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight" }));
    expect(app.prefs.get("affichage.veille")).toBe("bleu");
    await app.changerObsolete("destination", 1);
    expect(bini.disabled).toBe(false);
    expect(ligne("affichage.veille").textContent).not.toContain("BINI impossible");
  });

  it("près de l'aperçu : l'heure de fin et la suite, puis la veille ; rien sans compte", async () => {
    vi.useFakeTimers({ now: new Date(2026, 11, 28, 14, 35), toFake: ["Date"] });
    await lancer();
    tauri.changerEtat({ connecte: true, cible: "tableau", port: "COM3" });
    expect(bandeau()).toBe("");
    tauri.changerEtat({ veille: { etat: "compte", fin: DANS_10_MIN(), ensuite: "bini", raison: null } });
    expect(bandeau()).toBe("Affiché jusqu'à 14:45, puis BINI");
    const zone = document.querySelector(".veille-tableau") as HTMLElement;
    expect(zone.getAttribute("role")).toBe("status");
    // les événements suivants ne réécrivent pas la zone annoncée
    const enfant = zone.firstChild;
    tauri.changerEtat({ occupe: true });
    tauri.changerEtat({ occupe: false });
    expect(zone.firstChild).toBe(enfant);
    // « Comme en gare » qui n'a encore rien envoyé : le compte continue
    tauri.emettre("gare", suivi({ phase: "hors_ligne", train: null, positions: null, envoye: false, message: { cle: "gare.erreur.http", params: { code: 503 } } }));
    expect(bandeau()).toBe("Affiché jusqu'à 14:45, puis BINI");
    tauri.emettre("gare", suivi());
    tauri.changerEtat({ veille: undefined }); // son premier train est parti
    expect(bandeau()).toBe("");
    tauri.emettre("gare", { actif: false, phase: "arret" });
    tauri.emettre("envoye", { genre: "bini", suivi: false, positions: vueSierre().modules.map((m) => vueSierre().bini_palettes.find((v) => v.module === m.cle)?.position ?? m.neutre) });
    tauri.changerEtat({ veille: { etat: "en_veille", montre: "bini", raison: null } });
    expect(bandeau()).toBe("Tableau en veille : BINI");
    expect(document.querySelector(".ligne-suivi")?.textContent).not.toContain("Au tableau");
    tauri.changerEtat({ connecte: false, cible: null, port: null, veille: undefined });
    expect(bandeau()).toBe("");
  });

  it("BINI choisi mais impossible : la vraie suite, et la raison une seule fois, avec et sans « Comme en gare »", async () => {
    await lancer();
    const raison = { cle: "affichage.bini_absent" };
    tauri.changerEtat({ connecte: true, cible: "tableau", port: "COM3", veille: { etat: "compte", fin: Date.now() + 1000, ensuite: "bleu", raison } });
    for (const actif of [false, true]) {
      if (actif) tauri.emettre("gare", suivi({ phase: "chargement", train: null, positions: null, envoye: false }));
      expect(bandeau()).toMatch(/puis BLEU$/);
      const tout = document.querySelector(".ligne-suivi")?.textContent ?? "";
      expect(tout.split("valable.")).toHaveLength(2);
      expect(tout).toContain("Veille au BLEU à la place.");
    }
  });

  it("Échap dans le champ : le nombre tapé est abandonné, le compte ne repart pas", async () => {
    const app = await lancer();
    cocher(app, true);
    app.prefs.set("affichage.duree_min", 30);
    app.ouvrirParametres("connexion");
    const champ = document.querySelector<HTMLInputElement>("#duree-affichage") as HTMLInputElement;
    champ.focus();
    const avant = envoyes().length;
    champ.value = "5";
    champ.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    champ.dispatchEvent(new Event("blur"));
    expect(envoyes()).toHaveLength(avant);
    expect([app.prefs.get("affichage.duree_min"), champ.value]).toEqual([30, "30"]);
  });

  it("fin après minuit : « demain », dans les quatre langues", () => {
    const soir = new Date(2026, 11, 28, 23, 50);
    const v = { etat: "compte", fin: new Date(2026, 11, 29, 0, 20).getTime(), ensuite: "bleu", raison: null } as const;
    const lus = (["fr", "de", "it", "en"] as const).map((l) => {
      definirLangue(l);
      return texteVeille(v, soir).replace(/\s/g, " ");
    });
    expect(lus).toEqual(["Affiché jusqu'à demain 00:20, puis BLEU", "Angezeigt bis morgen 00:20, dann BLAU", "Visualizzato fino a domani alle 00:20, poi BLU", "Displayed until tomorrow 00:20, then BLUE"]);
    definirLangue("fr");
    expect(texteVeille(v, new Date(2026, 11, 29, 0, 1)).replace(/\s/g, " ")).toBe("Affiché jusqu'à 00:20, puis BLEU");
  });

  it("recherche : « durée » et « vérifier » trouvent le bon groupe, sans réveiller un réglage inactif", async () => {
    const app = await lancer();
    app.ouvrirParametres("connexion");
    const chercher = (x: string) => {
      const c = document.querySelector<HTMLInputElement>("#recherche-parametres") as HTMLInputElement;
      c.value = x;
      c.dispatchEvent(new Event("input"));
    };
    chercher("durée");
    expect(visible(app.maintenir)).toBe(true);
    expect(ligne("affichage.duree_min").hidden).toBe(true);
    cocher(app, true);
    app.prefs.set("affichage.duree_min", 30);
    chercher("vérifier");
    expect(visible(app.maintenir)).toBe(true);
    chercher("veille du tableau");
    expect([visible(ligne("affichage.veille")), visible(ligne("affichage.duree_min"))]).toEqual([true, false]);
    chercher("");
    expect([ligne("affichage.duree_min").hidden, ligne("affichage.veille").hidden]).toEqual([false, false]);
  });

  it("« Annuler les modifications » remet la durée et la veille, et le dit", async () => {
    const app = await lancer();
    cocher(app, true);
    app.ouvrirParametres("connexion");
    choix("affichage.duree_min", "limitee").click();
    choix("affichage.veille", "bini").click();
    const bt = bouton("Annuler les modifications");
    expect(bt?.title).toContain("durée et veille");
    bt?.click();
    expect([app.prefs.get("affichage.duree_min"), app.prefs.get("affichage.veille")]).toEqual([0, "bleu"]);
    expect(derniers()).toMatchObject({ duree_min: 0, veille: "bleu" });
    for (const c of ["afficher", "bini", "effacer"]) expect(tauri.recues(c)).toEqual([]);
  });
});

describe("une gare cliquée mais pas choisie n'est jamais oubliée en silence", () => {
  const lu = (el: Element | null | undefined) => (el?.textContent ?? "").replace(/\s+/g, " ").trim();
  const question = () => document.querySelector<HTMLDialogElement>("dialog.confirmation[open]");
  const libelles = () => [...(question()?.querySelectorAll("button") ?? [])].map(lu);
  const repondre = async (texte: string) => {
    bouton(texte, question() ?? document.createElement("div"))?.click();
    await calme();
  };
  const echap = (cible: EventTarget) => cible.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));

  interface Chemin {
    nom: string;
    page: (app: App) => HTMLElement;
    ouvrir: (app: App) => void;
    partir: (app: App) => void;
    parti: (app: App) => boolean;
  }
  const assistant = { page: (app: App) => app.assistant.element, ouvrir: (app: App) => app.ouvrirAssistant("panneau") };
  const parametres = { page: (app: App) => app.parametres.element, ouvrir: (app: App) => app.ouvrirParametres("panneau") };
  const CHEMINS: Chemin[] = [
    { nom: "assistant, « Suivant »", ...assistant, partir: (app) => bouton("Suivant", app.assistant.element)?.click(), parti: (app) => app.assistant.etape() === "securite" },
    { nom: "assistant, « Précédent »", ...assistant, partir: (app) => bouton("Précédent", app.assistant.element)?.click(), parti: (app) => app.assistant.etape() === "accueil" },
    { nom: "assistant, « Passer l'assistant »", ...assistant, partir: (app) => bouton("Passer l'assistant", app.assistant.element)?.click(), parti: (app) => !app.assistant.ouverte() },
    // rien en attente : la fermeture reste celle du navigateur, absente ici
    { nom: "assistant, Échap", ...assistant, partir: (app) => void (echap(document.body) && app.assistant.element.close()), parti: (app) => !app.assistant.ouverte() },
    { nom: "Paramètres, « Retour »", ...parametres, partir: (app) => bouton("Retour", app.parametres.element)?.click(), parti: (app) => !app.parametres.ouverte() },
    { nom: "Paramètres, Échap", ...parametres, partir: (app) => void echap(app.parametres.element), parti: (app) => !app.parametres.ouverte() },
    { nom: "Paramètres, bouton de l'en-tête", ...parametres, partir: (app) => app.btParametres.click(), parti: (app) => !app.parametres.ouverte() },
    { nom: "Paramètres, autre section", ...parametres, partir: () => document.querySelector<HTMLButtonElement>(".onglet-section[data-section=general]")?.click(), parti: (app) => app.parametres.sectionActive() === "general" },
    { nom: "Paramètres, section ouverte d'ailleurs", ...parametres, partir: (app) => app.ouvrirParametres("connexion"), parti: (app) => app.parametres.sectionActive() === "connexion" },
    { nom: "Paramètres, vers l'assistant", ...parametres, partir: (app) => app.ouvrirAssistant(), parti: (app) => app.assistant.ouverte() && !app.parametres.ouverte() },
  ];

  async function cliquer(page: HTMLElement, gare: string): Promise<void> {
    const champ = page.querySelector<HTMLInputElement>("[role=combobox]");
    if (!champ) throw new Error("recherche absente");
    champ.value = gare;
    champ.dispatchEvent(new Event("input"));
    page.querySelector<HTMLElement>(".option-gare")?.click();
    await calme();
  }
  const selection = (page: HTMLElement) => lu(page.querySelector("[aria-selected=true] .nom-gare"));

  describe.each(CHEMINS)("$nom", ({ page, ouvrir, partir, parti }) => {
    async function preparer(gare: string | null, avant: (f: FauxTauri) => void = () => undefined): Promise<App> {
      const app = await lancer({}, avant);
      ouvrir(app);
      await calme();
      if (gare !== null) await cliquer(page(app), gare);
      return app;
    }

    it("rien de cliqué : on part, sans question", async () => {
      const app = await preparer(null);
      expect(parti(app)).toBe(false);
      partir(app);
      expect([parti(app), question()]).toEqual([true, null]);
    });

    it("revenu sur le tableau actuel : on part, sans question", async () => {
      const app = await preparer("montclair");
      await cliquer(page(app), "sierre");
      partir(app);
      expect([parti(app), question(), tauri.choisi]).toEqual([true, null, null]);
    });

    it("choix possible, « Choisir ce tableau » : enregistré, puis on part", async () => {
      const app = await preparer("montclair");
      partir(app);
      await calme();
      expect(parti(app)).toBe(false);
      expect(lu(question()?.querySelector("h2"))).toBe("Choisir Montclair, voie 1 ?");
      expect(lu(question())).toContain("Tableau actuel : Sierre/Siders, voie 3");
      expect(libelles()).toEqual(["Choisir ce tableau", "Garder Sierre/Siders, voie 3"]);
      expect(fautes()).toEqual([]);
      await repondre("Choisir ce tableau");
      expect(tauri.choisi).toMatchObject({ id: "montclair-1", voie: "1" });
      expect([parti(app), question(), panneau().vue.gare]).toEqual([true, null, "Montclair"]);
    });

    it("choix possible, « Garder » : rien n'est enregistré, et la sélection revient au tableau actuel", async () => {
      const app = await preparer("montclair");
      partir(app);
      await calme();
      await repondre("Garder Sierre/Siders, voie 3");
      expect([parti(app), question(), tauri.choisi]).toEqual([true, null, null]);
      ouvrir(app);
      await calme();
      expect(selection(page(app))).toBe("Sierre/Siders");
      partir(app);
      expect([parti(app), question()]).toEqual([true, null]);
    });

    it("choix impossible : dit pourquoi et ce qui reste ; « Revenir » garde la sélection", async () => {
      const app = await preparer("rivebelle");
      partir(app);
      await calme();
      expect(lu(question()?.querySelector("h2"))).toBe("Choix impossible : Rivebelle-les-Bains");
      expect(lu(question())).toContain("une ligne s'écrit lettre par lettre");
      expect(lu(question())).toContain("Le tableau actuel reste Sierre/Siders, voie 3.");
      expect(libelles()).toEqual(["Revenir", "Garder Sierre/Siders, voie 3"]);
      expect(fautes()).toEqual([]);
      await repondre("Revenir");
      expect([parti(app), question(), selection(page(app))]).toEqual([false, null, "Rivebelle-les-Bains"]);
      partir(app);
      await calme();
      await repondre("Garder Sierre/Siders, voie 3");
      expect([parti(app), tauri.choisi]).toEqual([true, null]);
    });

    it("Échap dans la question : on reste, et la question revient au départ suivant", async () => {
      const app = await preparer("montclair");
      for (let i = 0; i < 2; i++) {
        partir(app);
        await calme();
        expect(libelles()).toHaveLength(2);
        echap(question() ?? document.body);
        await calme();
        expect([parti(app), question(), selection(page(app))]).toEqual([false, null, "Montclair"]);
      }
      expect(tauri.choisi).toBeNull();
    });

    it("enregistrement refusé : on reste sur la page, avec le message", async () => {
      const app = await preparer("montclair", (f) => (f.refus["choisir_panneau"] = { cle: "panneau.choix_non_enregistre", params: { raison: "Accès refusé" } }));
      partir(app);
      await calme();
      await repondre("Choisir ce tableau");
      expect([parti(app), question(), selection(page(app)), panneau().vue.gare]).toEqual([false, null, "Montclair", "Sierre/Siders"]);
      expect(lu(page(app).querySelector(".message[data-niveau=erreur]"))).toContain("ton choix n'a pas pu être enregistré. Réessaie. Accès refusé");
    });

    it("connecté : la question dit de déconnecter d'abord", async () => {
      const app = await preparer("montclair", (f) => (f.etat = { ...f.etat, connecte: true, cible: "tableau", port: "COM3" }));
      partir(app);
      await calme();
      expect(lu(question())).toContain("Déconnecte d'abord le tableau pour changer de gare.");
      expect(libelles()).toEqual(["Revenir", "Garder Sierre/Siders, voie 3"]);
    });

    it("sans tableau actuel : aucune phrase ne prétend en garder un", async () => {
      const app = await preparer(null, (f) => (f.vue = { ...vueSierre(), bloque: { cle: "panneau.aucun_choisi" } }));
      partir(app);
      expect([parti(app), question()]).toEqual([true, null]);
      ouvrir(app);
      await calme();
      for (const [gare, premier] of [["rivebelle", "Revenir"], ["montclair", "Choisir ce tableau"]] as const) {
        await cliquer(page(app), gare);
        partir(app);
        await calme();
        expect(lu(question())).toContain("Aucun tableau choisi : envois bloqués.");
        expect(lu(question())).not.toMatch(/Sierre|Garder|tableau actuel/i);
        expect(libelles()).toEqual([premier, "Continuer sans choisir"]);
        expect(fautes()).toEqual([]);
        if (premier === "Revenir") await repondre("Revenir");
      }
      await repondre("Continuer sans choisir");
      expect([parti(app), tauri.choisi, page(app).querySelector("[aria-selected=true]")]).toEqual([true, null, null]);
    });
  });

  it("autre gare, puis de nouveau la gare actuelle : sa voie revient aussi, sans question", async () => {
    const app = await lancer();
    await app.choisirPanneau({ id: "montclair-1", gare: "Montclair", voie: "2", type: "P5(3)", textes: false });
    app.ouvrirParametres("panneau");
    await calme();
    await cliquer(app.parametres.element, "rivebelle");
    await cliquer(app.parametres.element, "montclair");
    expect(app.parametres.element.querySelector<HTMLSelectElement>(".details-tableau select")?.value).toBe("2");
    bouton("Retour", app.parametres.element)?.click();
    expect([question(), app.parametres.ouverte()]).toEqual([null, false]);
  });

  it("tableau changé dans l'assistant : les Paramètres montrent le nouveau, sans question", async () => {
    const app = await lancer();
    app.ouvrirParametres("panneau");
    await calme();
    expect(selection(app.parametres.element)).toBe("Sierre/Siders");
    app.ouvrirAssistant("panneau");
    await calme();
    await cliquer(app.assistant.element, "montclair");
    bouton("Choisir ce tableau", app.assistant.element)?.click();
    await calme();
    bouton("Passer l'assistant", app.assistant.element)?.click();
    app.ouvrirParametres("panneau");
    await calme();
    expect(selection(app.parametres.element)).toBe("Montclair");
    bouton("Retour", app.parametres.element)?.click();
    expect([question(), app.parametres.ouverte()]).toEqual([null, false]);
  });

  it("deux clics sur « Suivant » : une seule question", async () => {
    const app = await lancer();
    app.ouvrirAssistant("panneau");
    await calme();
    await cliquer(app.assistant.element, "montclair");
    for (let i = 0; i < 2; i++) bouton("Suivant", app.assistant.element)?.click();
    await calme();
    expect(document.querySelectorAll("dialog.confirmation")).toHaveLength(1);
  });

  it("« Choisir ce tableau », puis « Suivant » aussitôt : attend la réponse, sans question", async () => {
    const app = await lancer();
    app.ouvrirAssistant("panneau");
    await calme();
    await cliquer(app.assistant.element, "montclair");
    bouton("Choisir ce tableau", app.assistant.element)?.click();
    bouton("Suivant", app.assistant.element)?.click();
    await calme();
    expect([question(), app.assistant.etape(), panneau().vue.gare]).toEqual([null, "securite", "Montclair"]);
  });

  it("même gare et même voie, autre type : les deux noms disent le type", async () => {
    const app = await lancer();
    await app.choisirPanneau({ id: "montclair-1", gare: "Montclair", voie: "2", type: "P5(3)", textes: false });
    app.ouvrirParametres("panneau");
    await calme();
    const radios = app.parametres.element.querySelectorAll<HTMLInputElement>("input[type=radio][value^=montclair]");
    radios[1]?.click();
    await calme();
    bouton("Retour", app.parametres.element)?.click();
    await calme();
    expect(lu(question()?.querySelector("h2"))).toBe("Choisir Montclair, voie 2 · P5(2) ?");
    expect(libelles()[1]).toBe("Garder Montclair, voie 2 · P5(3)");
  });

  it("gare cliquée depuis la recherche, dans une autre section : « Retour » demande aussi", async () => {
    const app = await lancer();
    app.ouvrirParametres("panneau");
    await calme();
    document.querySelector<HTMLButtonElement>(".onglet-section[data-section=general]")?.click();
    await cliquer(app.parametres.element, "montclair");
    bouton("Retour", app.parametres.element)?.click();
    await calme();
    expect(libelles()).toHaveLength(2);
  });

  describe.each<{ nom: string; connecter: (app: App) => void }>([
    { nom: "« Connecter »", connecter: (app) => app.btConnecter.click() },
    {
      nom: "« Reconnecter »",
      connecter: (app) => {
        app.log({ cle: "service.liaison_perdue", params: {} }, "erreur");
        expect(app.btAction.textContent).toBe("Reconnecter");
        app.btAction.click();
      },
    },
    { nom: "début de la calibration", connecter: (app) => void app.demarrer() },
  ])("ouvrir la liaison, $nom", ({ connecter }) => {
    const actions = () => tauri.recues("choisir_panneau", "connecter");
    async function preparer(gare: string | null, avant: (f: FauxTauri) => void = () => undefined): Promise<App> {
      const app = await lancer({}, avant);
      app.ouvrirParametres("panneau");
      await calme();
      if (gare !== null) await cliquer(app.parametres.element, gare);
      connecter(app);
      await calme();
      return app;
    }

    it("rien en attente : connecte tout de suite, sans question", async () => {
      await preparer(null);
      expect([question(), actions()]).toEqual([null, ["connecter"]]);
    });

    it("« Choisir ce tableau » : choisit, puis connecte, sans autre clic", async () => {
      const app = await preparer("montclair");
      expect(lu(question()?.querySelector("h2"))).toBe("Choisir Montclair, voie 1 ?");
      expect(libelles()).toEqual(["Choisir ce tableau", "Garder Sierre/Siders, voie 3"]);
      expect(actions()).toEqual([]);
      expect(fautes()).toEqual([]);
      await repondre("Choisir ce tableau");
      expect([question(), actions(), panneau().vue.gare, app.parametres.ouverte()]).toEqual([null, ["choisir_panneau", "connecter"], "Montclair", true]);
    });

    it("« Garder » : connecte sur le tableau actuel, choix possible ou non", async () => {
      for (const gare of ["montclair", "rivebelle"]) {
        const app = await preparer(gare);
        expect(actions()).toEqual([]);
        await repondre("Garder Sierre/Siders, voie 3");
        expect([question(), actions(), selection(app.parametres.element)]).toEqual([null, ["connecter"], "Sierre/Siders"]);
      }
    });

    it("« Revenir » : ne connecte pas, la sélection reste", async () => {
      const app = await preparer("rivebelle");
      expect(libelles()).toEqual(["Revenir", "Garder Sierre/Siders, voie 3"]);
      await repondre("Revenir");
      expect([question(), actions(), tauri.recues("palinc"), selection(app.parametres.element)]).toEqual([null, [], [], "Rivebelle-les-Bains"]);
    });

    it("Échap : ne connecte pas, et la question revient au clic suivant", async () => {
      const app = await preparer("montclair");
      echap(question() ?? document.body);
      await calme();
      expect([question(), actions(), tauri.recues("palinc"), selection(app.parametres.element)]).toEqual([null, [], [], "Montclair"]);
      connecter(app);
      await calme();
      expect(libelles()).toHaveLength(2);
    });

    it("enregistrement refusé : ne connecte pas, le message est sur la page", async () => {
      const app = await preparer("montclair", (f) => (f.refus["choisir_panneau"] = { cle: "panneau.choix_non_enregistre", params: { raison: "Accès refusé" } }));
      await repondre("Choisir ce tableau");
      expect([question(), actions(), tauri.recues("palinc"), panneau().vue.gare]).toEqual([null, ["choisir_panneau"], [], "Sierre/Siders"]);
      expect(lu(app.parametres.element.querySelector(".message[data-niveau=erreur]"))).toContain("Accès refusé");
    });
  });

  it("« Choisir ce tableau », puis « Connecter » aussitôt : le tableau d'abord, une seule connexion", async () => {
    const app = await lancer();
    app.ouvrirParametres("panneau");
    await calme();
    await cliquer(app.parametres.element, "montclair");
    bouton("Choisir ce tableau", app.parametres.element)?.click();
    for (let i = 0; i < 2; i++) app.btConnecter.click();
    await calme();
    expect([question(), tauri.recues("choisir_panneau", "connecter")]).toEqual([null, ["choisir_panneau", "connecter"]]);
  });

  it("question avant de connecter : les descriptions disent que le port s'ouvre, et si le train part", async () => {
    const app = await lancer();
    app.ouvrirParametres("panneau");
    await calme();
    await cliquer(app.parametres.element, "montclair");
    tauri.emettre("gare", suivi({ envoye: false }));
    app.btConnecter.click();
    await calme();
    const [choisir, garder] = [...(question()?.querySelectorAll("button") ?? [])].map((b) => b.title);
    // choisir un tableau arrête le suivi : rien ne part
    expect(choisir).toContain("Ne change pas ce que montre le tableau");
    expect(garder).toContain("envoie aussitôt le train suivi");
  });

  it("déconnecter : jamais de question", async () => {
    const app = await lancer({}, (f) => (f.etat = { ...f.etat, connecte: true, cible: "tableau", port: "COM3" }));
    app.ouvrirParametres("panneau");
    await calme();
    await cliquer(app.parametres.element, "montclair");
    app.btConnecter.click();
    await calme();
    expect([question(), tauri.recues("deconnecter")]).toEqual([null, ["deconnecter"]]);
  });

  it("« Tester la liaison » de l'assistant : jamais atteint avec un choix en attente", async () => {
    const app = await lancer();
    app.ouvrirParametres("panneau");
    await calme();
    await cliquer(app.parametres.element, "montclair");
    app.ouvrirAssistant();
    await calme();
    await repondre("Garder Sierre/Siders, voie 3");
    bouton("Suivant", app.assistant.element)?.click();
    await calme();
    await cliquer(app.assistant.element, "montclair");
    bouton("Suivant", app.assistant.element)?.click();
    await calme();
    await repondre("Garder Sierre/Siders, voie 3");
    bouton("Suivant", app.assistant.element)?.click();
    expect(app.assistant.etape()).toBe("connexion");
    document.querySelector<HTMLButtonElement>("#assistant-tester")?.click();
    await calme();
    expect([question(), tauri.recues("choisir_panneau", "connecter")]).toEqual([null, ["connecter"]]);
  });

  it("fermer la fenêtre de l'application : jamais bloqué", async () => {
    const app = await lancer();
    app.ouvrirParametres("panneau");
    await calme();
    await cliquer(app.parametres.element, "montclair");
    await app.fermer();
    expect([question(), tauri.recues("quitter"), tauri.choisi]).toEqual([null, ["quitter"], null]);
  });
});

describe("page rechargée pendant une connexion", () => {
  it.each([["tableau", "9600", "7E1"], ["modules", "19200", "8N2"]] as const)("%s : vitesse et format du profil, pas les premiers de la liste", async (cible, bauds, format) => {
    const app = await lancer({}, (f) => (f.etat = { ...f.etat, connecte: true, cible, port: "COM3" }));
    expect([app.baud.value, app.format.value]).toEqual([bauds, format]);
    expect(app.baud.disabled).toBe(true);
  });
});

describe("captures de mise à jour", () => {
  it.each(["0.8.0", "1.12.3", "2.0.0-beta.1"])("installée %s : la version d'exemple est toujours plus haute", async (version) => {
    const app = await lancer({ version, simulateur: true, capture: "maj-disponible" });
    await jouerCapture(app, "maj-disponible");
    const vues = [...(app.maj.bandeau.textContent ?? "").matchAll(/\d+\.\d+\.\d+/g)].map((x) => x[0].split(".").map(Number));
    const [exemple, installee] = vues;
    expect(vues).toHaveLength(2);
    const i = exemple?.findIndex((n, j) => n !== installee?.[j]) ?? -1;
    expect(exemple?.[i] ?? 0).toBeGreaterThan(installee?.[i] ?? 0);
  });
});

describe("noms de gare qui finissent par un point", () => {
  it("un seul point à la fin de la phrase, dans les quatre langues", () => {
    for (const l of ["fr", "de", "it", "en"]) {
      definirLangue(l);
      expect(traduireMessage({ cle: "panneau.choisi", params: { panneau: "Montclair i.E." } })).toMatch(/Montclair i\.E\.$/);
      expect(traduireMessage({ cle: "panneau.choisi", params: { panneau: "Montclair, voie 2" } })).toMatch(/Montclair, voie 2\.$/);
    }
    definirLangue("fr");
  });
});
