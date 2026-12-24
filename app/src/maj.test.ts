// @vitest-environment happy-dom
// Mises à jour : aucune requête avant la question, une seule recherche par
// ouverture, installation jamais pendant une opération, erreurs montrées.

import { beforeEach, describe, expect, it, vi } from "vitest";
import { definirLangue, m, PSEUDO, rendre, type Texte } from "./i18n";
import { MisesAJour, mega, type ActionsMaj } from "./maj";

const NOUVELLE = { version: "0.8.0", notes: "Une nouveauté.\n\nUne autre." };

function banc(sur: Partial<ActionsMaj> = {}) {
  const journal: string[] = [];
  let auDemarrage = true;
  let choix = false;
  const etat: { empechement: Texte | null } = { empechement: null };
  const actions: ActionsMaj = {
    version: "0.7.0",
    horsLigne: false,
    chercher: vi.fn(() => Promise.resolve(NOUVELLE)),
    telecharger: vi.fn(() => Promise.resolve(void journal.push("telecharger"))),
    installer: vi.fn(() => Promise.resolve(void journal.push("installer"))),
    enregistrer: vi.fn(() => Promise.resolve(void journal.push("enregistrer"))),
    empechement: () => etat.empechement,
    auDemarrage: () => auDemarrage,
    choixFait: () => choix,
    choisir: (v) => {
      auDemarrage = v;
      choix = true;
    },
    log: (x, niveau, discret) => journal.push(`${discret ? "discret" : "log"} ${niveau} ${rendre(x)}`),
    messageErreur: (e) => (e instanceof Error ? e.message : (e as Texte)),
    ...sur,
  };
  const maj = new MisesAJour(actions);
  document.body.replaceChildren(maj.bandeau, maj.carte, maj.annonce);
  return { maj, actions, journal, etat, accepte: () => (choix = true) };
}

const bouton = (racine: HTMLElement, texte: string) => [...racine.querySelectorAll<HTMLButtonElement>("button")].find((b) => b.textContent === texte);
const attendre = () => new Promise((r) => setTimeout(r, 0));

describe("mises à jour", () => {
  beforeEach(() => definirLangue("fr"));

  it("au premier démarrage : la question d'abord, aucune requête", async () => {
    const b = banc();
    await b.maj.auDemarrage();
    expect(b.actions.chercher).not.toHaveBeenCalled();
    expect(b.maj.bandeau.hidden).toBe(false);
    expect(b.maj.bandeau.textContent).toContain("adresse Internet (IP)");
    bouton(b.maj.bandeau, "Oui, chercher")?.click();
    await attendre();
    expect(b.actions.chercher).toHaveBeenCalledTimes(1);
    expect(b.maj.phase()).toBe("disponible");
  });

  it("« Non merci » : question fermée, jamais de recherche automatique", async () => {
    const b = banc();
    await b.maj.auDemarrage();
    bouton(b.maj.bandeau, "Non merci")?.click();
    await b.maj.auDemarrage();
    expect(b.maj.bandeau.hidden).toBe(true);
    expect(b.actions.chercher).not.toHaveBeenCalled();
    // la recherche demandée par le bouton reste possible
    bouton(b.maj.carte, "Chercher maintenant")?.click();
    await attendre();
    expect(b.actions.chercher).toHaveBeenCalledTimes(1);
  });

  it("une seule recherche automatique par ouverture", async () => {
    const b = banc();
    b.accepte();
    await b.maj.auDemarrage();
    await b.maj.auDemarrage();
    expect(b.actions.chercher).toHaveBeenCalledTimes(1);
  });

  it("simulateur et captures : jamais d'accès à Internet", async () => {
    const b = banc({ horsLigne: true });
    b.accepte();
    await b.maj.auDemarrage();
    await b.maj.chercher();
    expect(b.actions.chercher).not.toHaveBeenCalled();
    expect(bouton(b.maj.carte, "Chercher maintenant")?.disabled).toBe(true);
  });

  it("version proposée, notes, annonce ; « Plus tard » ferme le bandeau, pas la carte", async () => {
    const b = banc();
    b.accepte();
    await b.maj.auDemarrage();
    expect(b.maj.bandeau.textContent).toContain("FlapFlap 0.8.0 est disponible (version installée");
    expect(b.maj.bandeau.querySelectorAll("details p")).toHaveLength(2);
    expect(b.maj.annonce.textContent).toContain("0.8.0");
    bouton(b.maj.bandeau, "Plus tard")?.click();
    expect(b.maj.bandeau.hidden).toBe(true);
    expect(bouton(b.maj.carte, "Installer")).toBeDefined();
  });

  it("installer : téléchargement, enregistrement des réglages, puis installation", async () => {
    const b = banc();
    b.accepte();
    await b.maj.auDemarrage();
    b.journal.length = 0;
    bouton(b.maj.bandeau, "Installer")?.click();
    await attendre();
    expect(b.journal).toEqual(["telecharger", "enregistrer", "installer"]);
    expect(b.maj.phase()).toBe("installation");
  });

  it("opération en cours ou modules connectés : bouton inactif, raison affichée", async () => {
    const b = banc();
    b.accepte();
    await b.maj.auDemarrage();
    b.etat.empechement = m("maj.modules_connectes");
    b.maj.etatChange();
    const installer = bouton(b.maj.bandeau, "Installer");
    expect(installer?.disabled).toBe(true);
    expect(b.maj.bandeau.textContent).toContain("Les modules sont connectés");
    await b.maj.installer();
    expect(b.actions.telecharger).not.toHaveBeenCalled();
    b.etat.empechement = null;
    b.maj.etatChange();
    // même bouton, pas reconstruit : le focus reste dessus
    expect(bouton(b.maj.bandeau, "Installer")).toBe(installer);
    expect(installer?.disabled).toBe(false);
  });

  it("refus du Rust à l'installation : version toujours proposée, raison montrée", async () => {
    const b = banc({ installer: () => Promise.reject(m("maj.attendre_fin")) });
    b.accepte();
    await b.maj.auDemarrage();
    await b.maj.installer();
    expect(b.maj.phase()).toBe("disponible");
    expect(b.maj.bandeau.querySelector(".message")?.textContent).toContain("Installation possible à la fin");
  });

  it("sans Internet : échec automatique au journal seul, échec demandé affiché", async () => {
    const b = banc({ chercher: () => Promise.reject(m("maj.erreur.reseau", { erreur: "x" })) });
    b.accepte();
    await b.maj.auDemarrage();
    expect(b.maj.bandeau.hidden).toBe(true);
    expect(b.journal[0]).toMatch(/^discret alerte Mise à jour/);
    await b.maj.chercher();
    expect(b.journal[1]).toMatch(/^log alerte/);
    expect(b.maj.carte.querySelector(".message")?.textContent).toContain("Vérifie la connexion à Internet");
  });

  it("à jour : dit dans la carte, aucun bandeau", async () => {
    const b = banc({ chercher: () => Promise.resolve(null) });
    await b.maj.chercher();
    expect(b.maj.bandeau.hidden).toBe(true);
    expect(b.maj.carte.textContent).toContain("FlapFlap est à jour.");
    expect(b.maj.annonce.textContent).toBe("FlapFlap est à jour.");
  });

  it("progression : barre bornée, total inconnu : barre indéterminée", () => {
    const b = banc();
    b.maj.montrer({ phase: "telechargement", maj: NOUVELLE });
    const barre = b.maj.bandeau.querySelector("progress");
    expect(barre?.hasAttribute("value")).toBe(false);
    b.maj.progression({ recu: 1_300_000, total: 2_600_000 });
    expect(b.maj.bandeau.querySelector("progress")).toBe(barre);
    expect(barre?.value).toBe(1_300_000);
    expect(b.maj.bandeau.textContent?.replace(/\s/g, " ")).toContain("1,3 Mo sur 2,6 Mo");
    expect(mega(2_571_159, "en")).toBe("2.6");
  });

  it("aucun texte en dur : tout est pseudo-localisé", () => {
    definirLangue(PSEUDO);
    const b = banc();
    for (const e of [{ question: true }, { phase: "disponible", maj: { version: "0.8.0", notes: "" } }, { phase: "installation" }, { phase: "a_jour", question: false }] as const) {
      b.maj.montrer(e);
      const w = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
      for (let n = w.nextNode(); n; n = w.nextNode()) if (n.textContent?.trim()) expect(n.textContent).toMatch(/[[\]]/);
    }
  });
});
