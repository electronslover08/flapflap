// @vitest-environment happy-dom
// Case « obsolète » de la liste des palettes : elle ne choisit rien, n'envoie
// rien, ne ferme pas la liste, et marche au clavier sans gêner la recherche.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { definirLangue } from "../i18n";
import type { Mesureur } from "../palettes/ajuster";
import { changerPanneau, panneau, vueSierre } from "../panneau";
import type { PanneauVue } from "../types";
import { fermerCalque } from "./calques";
import { ListePalettes, SelecteurPalette, type ModeObsoletes } from "./selecteur";

const factice: Mesureur = { largeur: (x) => x.length * 7, interligne: () => 16 };

/** Vue où l'état d'une palette a été changé à la main. */
function changee(v: PanneauVue, cle: string, pos: number, obsolete: boolean): PanneauVue {
  const s = new Set(v.obsoletes[cle] ?? []);
  if (obsolete) s.add(pos);
  else s.delete(pos);
  return { ...v, obsoletes: { ...v.obsoletes, [cle]: [...s] }, obsoletes_perso: { ...v.obsoletes_perso, [cle]: { ...v.obsoletes_perso[cle], [String(pos)]: obsolete } } };
}

const auChangement = vi.fn();
const basculer = vi.fn((cle: string, pos: number) => {
  changerPanneau(changee(panneau().vue, cle, pos, !panneau().obsolete(cle, pos)));
  return Promise.resolve();
});

function ouvrir(mode: ModeObsoletes, cle = "destination"): { liste: ListePalettes; sel: SelecteurPalette } {
  const liste = new ListePalettes(factice, basculer);
  liste.mode = mode;
  const sel = new SelecteurPalette(cle, factice, liste, auChangement);
  document.body.append(sel.bouton);
  liste.ouvrir(sel, "");
  return { liste, sel };
}
const ligne = (l: ListePalettes, pos: number) => l.element.querySelector<HTMLElement>(`[data-position="${pos}"]`);
const caseDe = (l: ListePalettes, pos: number) => ligne(l, pos)?.querySelector<HTMLElement>(".case-obsolete") ?? null;
const touche = (l: ListePalettes, key: string, ctrlKey = false) => l.touche({ key, ctrlKey, preventDefault: () => undefined });

/** Une palette obsolète et une valable de « Destination » à Sierre. */
const obs = vueSierre().obsoletes["destination"]?.[0] ?? -1;
const val = 12;

beforeEach(() => {
  definirLangue("fr");
  document.body.replaceChildren();
  Element.prototype.scrollIntoView = () => undefined;
  basculer.mockClear();
  auChangement.mockClear();
});
afterEach(() => {
  fermerCalque();
  changerPanneau(vueSierre());
});

describe("case « obsolète »", () => {
  it("cocher : palette marquée, pas choisie, liste ouverte, recherche intacte, changement annoncé", async () => {
    const { liste, sel } = ouvrir("signaler");
    liste.taper("gen");
    const position = sel.position;
    expect(panneau().obsolete("destination", val)).toBe(false);
    caseDe(liste, val)?.click();
    await Promise.resolve();
    expect(basculer).toHaveBeenCalledWith("destination", val);
    expect(sel.position).toBe(position);
    expect(auChangement).not.toHaveBeenCalled();
    expect(liste.ouvert()).toBe(true);
    expect(liste.recherche.value).toBe("gen");
    expect(caseDe(liste, val)?.querySelector("input")?.checked).toBe(true);
    expect(ligne(liste, val)?.getAttribute("aria-label")).toContain("obsolète");
    expect(liste.element.querySelector("[role=status]")?.textContent).toContain("marquée obsolète");
    expect(caseDe(liste, val)?.title).toContain("Marquée obsolète par toi.");
    caseDe(liste, val)?.click();
    await Promise.resolve();
    expect(liste.element.querySelector("[role=status]")?.textContent).toContain("valable");
  });

  it("clavier : Ctrl+Espace change la ligne surlignée ; l'espace seule reste à la recherche", async () => {
    const { liste } = ouvrir("signaler");
    liste.taper("geneve aeroport");
    touche(liste, " ");
    expect(basculer).not.toHaveBeenCalled();
    touche(liste, " ", true);
    await Promise.resolve();
    expect(basculer).toHaveBeenCalledWith("destination", liste.visibles[0]?.position);
    expect(liste.ouvert()).toBe(true);
    expect(liste.recherche.getAttribute("aria-keyshortcuts")).toBe("Control+Space");
    expect(liste.recherche.getAttribute("aria-activedescendant")).toBe("palette-0");
  });

  it("ni case ni raccourci pour la palette bleue et le module absent", async () => {
    const { liste, sel } = ouvrir("signaler");
    expect(caseDe(liste, panneau().neutre("destination"))).toBeNull();
    expect(caseDe(liste, -1)).toBeNull();
    expect(sel.position).toBe(panneau().neutre("destination"));
    touche(liste, " ", true); // ligne surlignée : la palette bleue
    await Promise.resolve();
    expect(basculer).not.toHaveBeenCalled();
  });

  it("la case n'entre pas dans l'ordre de tabulation", () => {
    const { liste } = ouvrir("signaler");
    for (const c of liste.element.querySelectorAll<HTMLInputElement>(".case-obsolete input")) expect(c.tabIndex).toBe(-1);
  });
});

describe("les trois modes", () => {
  it("afficher : aucune marque, aucune case, la palette est là", () => {
    const { liste } = ouvrir("afficher");
    expect(ligne(liste, obs)).not.toBeNull();
    expect(liste.element.querySelectorAll(".marque-obsolete")).toHaveLength(0);
    expect(liste.pied.hidden).toBe(true);
  });

  it("signaler : marque en toutes lettres à côté du dessin", () => {
    const { liste } = ouvrir("signaler");
    expect(ligne(liste, obs)?.querySelector(".marque-obsolete:not(.eteinte)")?.textContent).toBe("obsolète");
    expect(ligne(liste, val)?.querySelector(".marque-obsolete:not(.eteinte)")).toBeNull();
  });

  it("cacher : retirées des listes et de la recherche, comptées, montrées le temps de la liste", () => {
    const { liste, sel } = ouvrir("cacher");
    const n = vueSierre().obsoletes["destination"]?.length ?? 0;
    expect(ligne(liste, obs)).toBeNull();
    expect(liste.pied.hidden).toBe(false);
    expect(liste.pied.textContent).toContain(String(n));
    // ↓ après la dernière ligne mène au bouton, ↑ en revient
    liste.surligne = liste.visibles.length - 1;
    touche(liste, "ArrowDown");
    expect(document.activeElement).toBe(liste.btMontrer);
    liste.btMontrer.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowUp" }));
    expect(document.activeElement).toBe(liste.recherche);
    liste.btMontrer.click();
    expect(ligne(liste, obs)).not.toBeNull();
    expect(liste.pied.hidden).toBe(true);
    expect(liste.ouvert()).toBe(true);
    fermerCalque();
    liste.ouvrir(sel, "");
    expect(ligne(liste, obs)).toBeNull();
  });

  it("cacher : la palette déjà choisie reste montrée et signalée, jamais remplacée", () => {
    const { liste, sel } = ouvrir("cacher");
    fermerCalque();
    sel.definir(obs);
    expect(sel.position).toBe(obs);
    expect(sel.bouton.querySelector(".marque-obsolete")).not.toBeNull();
    expect(sel.bouton.getAttribute("aria-label")).toContain("palette obsolète");
    liste.ouvrir(sel, "");
    expect(ligne(liste, obs)).not.toBeNull();
  });

  it("cacher : une palette qui vient d'être cochée reste sous la souris", async () => {
    const { liste } = ouvrir("cacher");
    caseDe(liste, val)?.click();
    await Promise.resolve();
    expect(ligne(liste, val)).not.toBeNull();
    liste.taper("gen");
    expect(ligne(liste, val)).not.toBeNull();
  });

  it("une obsolète se choisit quand même", () => {
    const { liste, sel } = ouvrir("signaler");
    ligne(liste, obs)?.click();
    expect(sel.position).toBe(obs);
    expect(auChangement).toHaveBeenCalledOnce();
  });
});
