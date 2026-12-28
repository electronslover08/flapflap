// @vitest-environment happy-dom
// Assistant de démarrage (lot 5) : étapes, sorties (Passer, Échap, Commencer :
// « fait » ; simulateur : pas « fait »), test de liaison par l'action fournie,
// aucun texte en dur.

import { beforeEach, describe, expect, it, vi } from "vitest";
import { PSEUDO, definirLangue, m } from "./i18n";
import type { Liaison, Theme } from "./types";
import type { ChoixTableau } from "./composants/choix_panneau";
import { Assistant, type ActionsAssistant, type ResultatTest } from "./vues/assistant";

function actions(sur: Partial<ActionsAssistant> = {}): ActionsAssistant & { journal: string[] } {
  const journal: string[] = [];
  let theme: Theme = "system";
  let liaison: Liaison = "envoi_seul";
  let port = "COM3";
  return {
    journal,
    langues: () => [{ valeur: "systeme", libelle: "Langue de Windows", lang: "" }],
    langue: () => "systeme",
    choisirLangue: (v) => journal.push(`langue ${v}`),
    theme: () => theme,
    choisirTheme: (v) => {
      theme = v;
      journal.push(`theme ${v}`);
    },
    ports: () => [{ nom: "COM3", libelle: "COM3" }, { nom: "COM4", libelle: "COM4" }],
    port: () => port,
    choisirPort: (v) => {
      port = v;
      journal.push(`port ${v}`);
    },
    actualiserPorts: () => Promise.resolve(),
    // testé à part (choix_panneau.test.ts)
    choixTableau: () => ({ element: document.createElement("div"), traduire: () => undefined, ouvrir: () => Promise.resolve(), etatChange: () => undefined, enAttente: () => false, quitter: (suite: () => void) => suite() }) as unknown as ChoixTableau,
    liaison: () => liaison,
    choisirLiaison: (v) => {
      liaison = v;
      journal.push(`liaison ${v}`);
    },
    majAuDemarrage: () => true,
    choisirMaj: (v) => journal.push(`maj ${v}`),
    connecte: () => false,
    testImpossible: () => null,
    tester: () => Promise.resolve<ResultatTest>({ niveau: "ok", texte: m("assistant.test.ouvert", { port }) }),
    suiviActif: () => false,
    simulateurPropose: () => true,
    essayerSimulateur: () => journal.push("simulateur"),
    fait: () => journal.push("fait"),
    ...sur,
  };
}

const bouton = (a: Assistant, texte: string) => [...a.element.querySelectorAll<HTMLButtonElement>("button")].find((b) => b.textContent?.trim() === texte && !b.hidden);

describe("assistant de démarrage", () => {
  beforeEach(() => {
    definirLangue("fr");
    document.body.replaceChildren();
  });

  it("cinq étapes, sans conditions à accepter ; Commencer : « fait »", () => {
    const x = actions();
    const a = new Assistant(x);
    a.ouvrir();
    expect(a.ouverte()).toBe(true);
    expect(a.etape()).toBe("accueil");
    expect(bouton(a, "Précédent")).toBeUndefined();
    for (const e of ["panneau", "securite", "connexion", "fin"]) {
      bouton(a, "Suivant")?.click();
      expect(a.etape()).toBe(e);
    }
    expect(a.element.textContent).toContain("Étape 5 sur 5");
    expect(bouton(a, "Passer l'assistant")).toBeUndefined();
    bouton(a, "Précédent")?.click();
    expect(a.etape()).toBe("connexion");
    bouton(a, "Suivant")?.click();
    bouton(a, "Commencer")?.click();
    expect(a.ouverte()).toBe(false);
    expect(x.journal).toEqual(["fait"]);
  });

  it("Échap : seulement « fait »", () => {
    const x = actions();
    const a = new Assistant(x);
    a.ouvrir("securite");
    a.element.close(); // Échap : fermeture native du <dialog>
    expect(a.ouverte()).toBe(false);
    expect(x.journal).toEqual(["fait"]);
  });

  it("Passer : seulement « fait », rien d'autre", () => {
    const x = actions();
    const a = new Assistant(x);
    a.ouvrir();
    bouton(a, "Passer l'assistant")?.click();
    expect(a.ouverte()).toBe(false);
    expect(x.journal).toEqual(["fait"]);
  });

  it("simulateur : fermé sans « fait » (l'assistant reviendra avec le vrai matériel)", () => {
    const x = actions();
    const a = new Assistant(x);
    a.ouvrir();
    bouton(a, "Essayer avec le simulateur")?.click();
    expect(a.ouverte()).toBe(false);
    expect(x.journal).toEqual(["simulateur"]);
    const sans = new Assistant(actions({ simulateurPropose: () => false }));
    sans.ouvrir();
    expect(bouton(sans, "Essayer avec le simulateur")).toBeUndefined();
  });

  it("choix transmis aux actions (mêmes contrôles que Paramètres)", () => {
    const x = actions();
    const a = new Assistant(x);
    a.ouvrir("accueil");
    bouton(a, "Sombre")?.click();
    const maj = a.element.querySelector<HTMLInputElement>("#assistant-maj");
    expect(maj?.checked).toBe(true);
    maj?.click();
    a.ouvrir("connexion");
    const port = a.element.querySelector<HTMLSelectElement>("#assistant-port");
    if (!port) throw new Error("liste des ports absente");
    port.value = "COM4";
    port.dispatchEvent(new Event("change"));
    const relecture = a.element.querySelector<HTMLInputElement>("#assistant-relecture");
    if (!relecture) throw new Error("choix relecture absent");
    relecture.checked = true;
    relecture.dispatchEvent(new Event("change"));
    expect(x.journal).toEqual(["theme dark", "maj false", "port COM4", "liaison relecture"]);
    a.ouvrir("fin");
    expect(a.element.textContent?.replace(/[\s  ]+/g, " ")).toContain("Port : COM4 · RS232 : avec relecture");
  });

  it("test : bouton désactivé avec la raison, résultat affiché", async () => {
    const occupe = new Assistant(actions({ testImpossible: () => "Une opération est en cours : attends sa fin." }));
    occupe.ouvrir("connexion");
    expect(occupe.element.querySelector<HTMLButtonElement>("#assistant-tester")?.disabled).toBe(true);
    expect(occupe.element.querySelector(".statut-test")?.textContent).toContain("attends sa fin");

    const tester = vi.fn(() => Promise.resolve<ResultatTest>({ niveau: "erreur", texte: m("service.pas_de_reponse", { adresse: "020" }) }));
    const a = new Assistant(actions({ tester }));
    a.ouvrir("connexion");
    a.element.querySelector<HTMLButtonElement>("#assistant-tester")?.click();
    expect(a.element.querySelector(".statut-test")?.textContent).toContain("Test en cours");
    await Promise.resolve();
    await Promise.resolve();
    expect(tester).toHaveBeenCalledTimes(1);
    const message = a.element.querySelector(".statut-test .message");
    expect(message?.getAttribute("data-niveau")).toBe("erreur");
    expect(message?.textContent).toContain("Pas de réponse de l'adresse 020");
  });

  it("langue changée à chaud : étape reconstruite dans la nouvelle langue", () => {
    const a = new Assistant(actions());
    a.ouvrir("securite");
    expect(a.element.textContent).toContain("Sécurité et matériel");
    definirLangue("de");
    a.traduire();
    expect(a.element.textContent).toContain("Sicherheit und Hardware");
    expect(a.element.textContent).toContain("Schritt 3 von 5");
    expect(a.etape()).toBe("securite");
  });

  it("aucun texte en dur : en pseudo-langue, tout texte affiché est pseudo-localisé", () => {
    definirLangue(PSEUDO);
    const a = new Assistant(actions());
    for (const e of ["accueil", "securite", "connexion", "fin"]) {
      a.ouvrir(e);
      const nus: string[] = [];
      const w = document.createTreeWalker(a.element, NodeFilter.SHOW_TEXT);
      for (let n = w.nextNode(); n; n = w.nextNode()) {
        const s = n.textContent?.trim() ?? "";
        // options : données fournies (ports, langues) ; un texte pseudo-localisé
        // est entre crochets, ou (paragraphe du milieu) sans voyelle non accentuée
        if (!s || n.parentElement?.closest("option")) continue;
        if (!/[[\]]/.test(s) && /[aeioucnyAEIOUCNY]/.test(s)) nus.push(s);
      }
      expect(nus, e).toEqual([]);
    }
  });
});
