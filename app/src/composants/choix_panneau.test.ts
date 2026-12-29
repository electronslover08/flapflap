// @vitest-environment happy-dom
// Choix du tableau : gare (sans accents), voie, type, aperçu avant de valider,
// raisons des refus. Gares inventées.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { resume, vueSansTextes, vueValbourg } from "../../donnees-test/fictifs";
import { definirLangue, m } from "../i18n";
import { changerPanneau, definirMotsVoie, vueSierre } from "../panneau";
import type { ChoixPanneau, ImportCatalogue, ListePanneaux, PanneauVue } from "../types";
import { ChoixTableau, type ContexteChoix } from "./choix_panneau";

const LISTE: ListePanneaux = {
  panneaux: [
    vueSierre(),
    vueValbourg(),
    resume("montclair-p53", "Montclair-les-Prés", "P5(3)", ["10", "2", "1"]),
    resume("montclair-p52", "Montclair-les-Prés", "P5(2)", ["2"], { remarque: "à confirmer" }),
    resume("montclair-p02", "Montclair-les-Prés", "P0(2)", ["2"], { refus: m("panneau.non_pris_en_charge", { raison: m("panneau.raison.heure_seule") }) }),
    resume("epervieres", "Épervières", "P3v(2)", null),
    resume("rivebelle", "Rivebelle", "P7v(5)", null, { refus: m("panneau.non_pris_en_charge", { raison: m("panneau.raison.lettres") }) }),
  ],
  erreurs: [],
};

const calme = () => new Promise((r) => setTimeout(r, 0));
let connecte = false;
let importe: ImportCatalogue | null = null;
const choisir = vi.fn((c: ChoixPanneau) => {
  changerPanneau(vue(c));
  return Promise.resolve();
});
const apercu = vi.fn((c: ChoixPanneau) => Promise.resolve(vue(c)));
let mots: Record<string, string> = {};
const choisirMot = vi.fn((gare: string, mot: string | null) => {
  mots = Object.fromEntries(Object.entries({ ...mots, [gare]: mot }).filter((x): x is [string, string] => x[1] !== null));
  definirMotsVoie(mots);
});

function vue(c: ChoixPanneau): PanneauVue {
  if (c.id === "sierre-voie-3") return vueSierre();
  if (c.id === "valbourg-5") return vueValbourg();
  return vueSansTextes(c.type, { id: c.id, gare: c.gare, voie: c.voie, nom: c.voie ? m("panneau.nom", { gare: c.gare, voie: c.voie }) : m("panneau.gare_inconnue", { gare: c.gare }) });
}

async function creer(liste = LISTE, sur: Partial<ContexteChoix> = {}): Promise<ChoixTableau> {
  const c = new ChoixTableau({
    mesureur: { largeur: (x) => x.length * 7, interligne: () => 16 },
    lister: () => Promise.resolve(liste),
    apercu,
    importer: () => Promise.resolve(importe),
    choisir,
    choisirMot,
    connecte: () => connecte,
    occupe: () => false,
    adresse: () => "020",
    dossier: "C:\\essai\\panneaux",
    messageErreur: (e) => String(e),
    ...sur,
  });
  document.body.replaceChildren(c.element);
  await c.ouvrir();
  return c;
}
const gares = (c: ChoixTableau) => [...c.element.querySelectorAll(".nom-gare")].map((x) => x.textContent);
async function chercher(c: ChoixTableau, texte: string, prendre = true): Promise<void> {
  c.recherche.value = texte;
  c.recherche.dispatchEvent(new Event("input"));
  if (prendre) c.element.querySelector<HTMLElement>(".option-gare")?.click();
  await calme();
}
const texte = (c: ChoixTableau) => (c.element.textContent ?? "").replace(/\s/g, " ");

beforeEach(() => {
  definirLangue("fr");
  connecte = false;
  importe = null;
  choisir.mockClear();
  apercu.mockClear();
  choisirMot.mockClear();
  definirMotsVoie((mots = {}));
});
afterEach(() => void changerPanneau(vueSierre()));

describe("choix du tableau", () => {
  it("s'ouvre sur le tableau actuel, déjà choisi", async () => {
    const c = await creer();
    expect(texte(c)).toContain("Tableau actuel : Sierre/Siders, voie 3");
    expect(c.btChoisir.disabled).toBe(true);
    expect(c.btChoisir.title).toBe("C'est déjà le tableau actuel.");
  });

  it("recherche sans accents ni tirets ; aucune gare : le dit", async () => {
    const c = await creer();
    await chercher(c, "epervieres", false);
    expect(gares(c)).toEqual(["Épervières"]);
    await chercher(c, "les pres", false);
    expect(gares(c)).toEqual(["Montclair-les-Prés"]);
    await chercher(c, "zzz", false);
    expect(texte(c)).toContain("Aucune gare");
  });

  it("« textes connus » distingue les gares ; toutes connues, la mention disparaît", async () => {
    const mentions = (c: ChoixTableau) => c.element.querySelectorAll(".option-gare .legende").length;
    const c = await creer();
    await chercher(c, "", false);
    expect(mentions(c)).toBe(2);
    expect(mentions(await creer({ panneaux: [vueSierre(), vueValbourg()], erreurs: [] }))).toBe(0);
  });

  it("clavier : les flèches passent d'une gare à l'autre depuis la recherche", async () => {
    const c = await creer();
    await chercher(c, "", false);
    const avant = c.element.querySelector("[aria-selected=true]")?.textContent;
    c.recherche.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowUp" }));
    await calme();
    const apres = c.element.querySelector("[aria-selected=true]");
    expect(apres?.textContent).not.toBe(avant);
    expect(c.recherche.getAttribute("aria-activedescendant")).toBe(apres?.id);
  });

  it("voies dans l'ordre des quais ; deux types sur la même voie : tous proposés, le refusé avec sa raison", async () => {
    const c = await creer();
    await chercher(c, "montclair");
    const voie = c.element.querySelector("select");
    expect([...(voie?.options ?? [])].map((o) => o.value)).toEqual(["1", "2", "10"]);
    expect(c.element.querySelectorAll("input[type=radio]")).toHaveLength(0);
    if (!voie) throw new Error("liste des voies absente");
    voie.value = "2";
    voie.dispatchEvent(new Event("change"));
    await calme();
    const radios = [...c.element.querySelectorAll<HTMLInputElement>("input[type=radio]")];
    expect(radios.map((r) => [r.value, r.disabled])).toEqual([["montclair-p53", false], ["montclair-p52", false], ["montclair-p02", true]]);
    expect(texte(c)).toContain("seule l'heure est à palettes");
    radios[1]?.click();
    await calme();
    expect(texte(c)).toContain("à confirmer");
    c.btChoisir.click();
    await calme();
    expect(choisir).toHaveBeenCalledWith({ id: "montclair-p52", gare: "Montclair-les-Prés", voie: "2", type: "P5(2)", textes: false });
    expect(texte(c)).toContain("Tableau choisi : Montclair-les-Prés, voie 2");
  });

  it("voie inconnue : saisie libre, facultative ; aperçu et rappel de l'adresse avant de valider", async () => {
    const c = await creer();
    await chercher(c, "epervieres");
    expect(apercu).toHaveBeenLastCalledWith({ id: "epervieres", gare: "Épervières", voie: null, type: "P3v(2)", textes: false });
    expect(c.element.querySelector(".toile-choix canvas")?.getAttribute("aria-label")).toContain("P3v(2)");
    expect(texte(c)).toContain("L'adresse du contrôleur reste 020");
    expect(texte(c)).toContain("les listes montrent les numéros");
    const champ = c.element.querySelector<HTMLInputElement>(".details-tableau input[type=text]");
    if (!champ) throw new Error("champ de la voie absent");
    champ.value = " 7 ";
    champ.dispatchEvent(new Event("input"));
    champ.dispatchEvent(new Event("change"));
    c.btChoisir.click();
    await calme();
    expect(choisir).toHaveBeenCalledWith({ id: "epervieres", gare: "Épervières", voie: "7", type: "P3v(2)", textes: false });
  });

  it("mot de la plaque : automatique, ou choisi pour toute la gare, même connecté et sans changer de tableau", async () => {
    connecte = true;
    const c = await creer();
    const liste = () => c.element.querySelector<HTMLSelectElement>('select[id$="-mot"]');
    const lignes = () => [...(liste()?.options ?? [])].map((o) => (o.textContent ?? "").replace(/\s/g, " "));
    const prendre = (mot: string) => {
      const l = liste();
      if (!l) throw new Error("liste des mots absente");
      l.value = mot;
      l.dispatchEvent(new Event("change"));
    };
    // Sierre : « Voie » est l'automatique, il ne se propose pas deux fois
    expect(lignes()).toEqual(["Automatique : Voie", "Gleis", "Binario", "Gleis/Voie", "Aucun"]);
    prendre("");
    expect(choisirMot).toHaveBeenLastCalledWith("Sierre/Siders", "");
    expect(liste()?.value).toBe("");
    // gare sans mot connu : « Aucun » est l'automatique
    await chercher(c, "epervieres");
    expect(lignes()).toEqual(["Automatique : aucun", "Voie", "Gleis", "Binario", "Gleis/Voie"]);
    prendre("Binario");
    expect(mots).toEqual({ "Sierre/Siders": "", Épervières: "Binario" });
    await chercher(c, "montclair");
    await chercher(c, "epervieres");
    expect(liste()?.value).toBe("Binario");
    liste()!.selectedIndex = 0;
    liste()?.dispatchEvent(new Event("change"));
    expect(choisirMot).toHaveBeenLastCalledWith("Épervières", null);
    // remis à l'automatique ailleurs (annulé, réinitialisé) : la liste suit
    prendre("Gleis");
    definirMotsVoie((mots = {}));
    c.motChange();
    expect(liste()?.selectedIndex).toBe(0);
    expect(choisir).not.toHaveBeenCalled();
  });

  it("mot de la plaque : rien à choisir pour un tableau sans plaque", async () => {
    const c = await creer(LISTE, { apercu: (x) => Promise.resolve({ ...vue(x), sans_plaque: true }) });
    expect(c.element.querySelector('select[id$="-mot"]')).toBeNull();
  });

  it("type non pris en charge : visible, avec la raison, impossible à choisir", async () => {
    const c = await creer();
    await chercher(c, "rivebelle");
    expect(texte(c)).toContain("P7v(5)");
    expect(texte(c)).toContain("Non pris en charge : une ligne s'écrit lettre par lettre");
    expect(c.btChoisir.disabled).toBe(true);
    expect(c.btChoisir.title).toContain("lettre par lettre");
    expect(apercu).not.toHaveBeenCalledWith(expect.objectContaining({ id: "rivebelle" }));
  });

  it("connecté : grisé avec la raison", async () => {
    connecte = true;
    const c = await creer();
    await chercher(c, "valbourg");
    expect(c.btChoisir.disabled).toBe(true);
    expect(c.btChoisir.title).toBe("Déconnecte d'abord le tableau pour changer de gare.");
    connecte = false;
    c.etatChange();
    expect(c.btChoisir.disabled).toBe(false);
  });

  it("tableau introuvable : aucune gare choisie à sa place", async () => {
    changerPanneau({ ...vueSierre(), bloque: m("panneau.introuvable", { id: "valbourg-9" }) });
    const c = await creer();
    expect(texte(c)).toContain("valbourg-9");
    expect(c.element.querySelector("[aria-selected=true]")).toBeNull();
    await chercher(c, "sierre");
    expect(c.btChoisir.disabled).toBe(false);
  });

  it("import : bilan, raisons des refus (cinq au plus, puis leur nombre), tableau actuel repris", async () => {
    changerPanneau(vueValbourg());
    importe = { importes: ["valbourg-5"], refuses: Array.from({ length: 8 }, (_, i) => m("panneau.refuse", { fichier: `f${i}.json`, raisons: "r" })) };
    const c = await creer();
    expect(c.btChoisir.disabled).toBe(true);
    [...c.element.querySelectorAll("button")].find((b) => b.textContent?.includes("Importer un catalogue"))?.click();
    await calme();
    expect(texte(c)).toContain("1 tableau importé.");
    expect(texte(c)).toContain("8 fichiers refusés");
    expect(c.element.querySelectorAll(".message li")).toHaveLength(6);
    expect(texte(c)).toContain("et 3 autres");
    expect(c.btChoisir.disabled).toBe(false);
  });

  it("tableau actuel réimporté : dit qu'il faut le choisir de nouveau, jusqu'à ce que ce soit fait", async () => {
    const c = await creer();
    const reprendre = "Choisis-le à nouveau pour employer les nouvelles.";
    importe = { importes: ["valbourg-5"], refuses: [] } as ImportCatalogue;
    c.element.querySelectorAll<HTMLButtonElement>(".separe button")[0]?.click();
    await calme();
    expect(texte(c)).not.toContain(reprendre);
    importe = { importes: ["sierre-voie-3"], refuses: [] } as ImportCatalogue;
    c.element.querySelectorAll<HTMLButtonElement>(".separe button")[0]?.click();
    await calme();
    expect(texte(c)).toContain(reprendre);
    c.btChoisir.click();
    await calme();
    expect(texte(c)).not.toContain(reprendre);
  });

  it("erreur du choix : montrée, rien n'est changé", async () => {
    const c = await creer(LISTE, { choisir: () => Promise.reject(new Error("refus")) });
    await chercher(c, "valbourg");
    c.btChoisir.click();
    await calme();
    expect(texte(c)).toContain("refus");
    expect(texte(c)).toContain("Tableau actuel : Sierre/Siders");
  });
});
