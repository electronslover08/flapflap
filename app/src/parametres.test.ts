// @vitest-environment happy-dom
// Page Paramètres (lot 4) : textes de chaque réglage du schéma, réglages
// réellement lus par l'application, lignes génériques (pastille « Modifié »,
// rétablir), recherche, réinitialisation totale, dialogue de confirmation.

import { afterEach, describe, expect, it } from "vitest";
import fr from "../i18n/fr.json";
import { confirmer } from "./composants/dialogue";
import { LigneReglage, sourcePreference } from "./composants/reglage";
import { h } from "./dom";
import { definirLangue } from "./i18n";
import { DEFINITIONS, Preferences, clesAReinitialiser, defauts } from "./preferences";
import { PageParametres } from "./vues/parametres";

const SOURCES = import.meta.glob<string>("./**/*.ts", { query: "?raw", import: "default", eager: true });
const code = Object.entries(SOURCES)
  .filter(([chemin]) => !chemin.endsWith(".test.ts"))
  .map(([, s]) => s)
  .join("\n");
const textes = fr as Record<string, unknown>;

afterEach(() => {
  definirLangue("fr");
  document.body.replaceChildren();
});

describe("schéma des préférences", () => {
  it("chaque réglage a son libellé, son aide et le nom de ses valeurs", () => {
    const manquantes: string[] = [];
    for (const d of DEFINITIONS) {
      // jeux et accent (section Apparence), mot des plaques de voie (à côté de la voie) : contrôles dédiés
      if (["jeu", "accent", "jeux", "mots_voie"].includes(d.type) || d.cle === "apparence.accent_barre_titre" || d.etat) continue;
      for (const k of [`reglage.${d.cle}`, `reglage.${d.cle}.aide`]) if (!(k in textes)) manquantes.push(k);
      // langues : nommées dans leur propre langue (langue.nom de chaque dictionnaire)
      if (d.type === "choix" && d.cle !== "general.langue") {
        for (const v of d.valeurs ?? []) if (!(`reglage.${d.cle}.${v}` in textes)) manquantes.push(`reglage.${d.cle}.${v}`);
      }
    }
    expect(manquantes).toEqual([]);
  });

  it("chaque réglage est lu quelque part dans l'application (aucun réglage sans effet)", () => {
    const orphelins = DEFINITIONS.map((d) => d.cle).filter((cle) => !code.includes(`"${cle}"`));
    expect(orphelins).toEqual([]);
  });

  it("« Tout réinitialiser » garde les jeux de couleurs personnalisés", () => {
    const cles = DEFINITIONS.map((d) => d.cle);
    const r = clesAReinitialiser(cles);
    expect(r).not.toContain("apparence.jeux_perso");
    // états mémorisés (position de la fenêtre…) : jamais remis à zéro
    expect(r).not.toContain("disposition.fenetre");
    expect(r).toHaveLength(cles.length - 1 - DEFINITIONS.filter((d) => d.etat).length);
  });
});

describe("ligne de réglage", () => {
  it("pastille « Modifié » et rétablir la valeur par défaut", () => {
    const p = new Preferences(defauts(), () => Promise.resolve());
    const l = new LigneReglage("apparence.animations", sourcePreference(p, "apparence.animations"));
    document.body.append(l.element);
    const badge = l.element.querySelector<HTMLElement>(".badge-modifie");
    const retablir = l.element.querySelector<HTMLButtonElement>(".controle-parametre .bouton");
    expect(badge?.hidden).toBe(true);
    p.set("apparence.animations", false);
    expect(badge?.hidden).toBe(false);
    expect(l.element.hasAttribute("data-modifie")).toBe(true);
    expect(retablir?.getAttribute("aria-label")).toBe("Rétablir la valeur par défaut : activé");
    retablir?.click();
    expect(p.get("apparence.animations")).toBe(true);
    expect(badge?.hidden).toBe(true);
  });

  it("liste de valeurs usuelles pour un entier, valeur du fichier comprise", () => {
    const p = new Preferences(defauts(), () => Promise.resolve());
    p.set("journal.lignes_max", 3000);
    const l = new LigneReglage("journal.lignes_max", sourcePreference(p, "journal.lignes_max"));
    const valeurs = [...l.element.querySelectorAll("option")].map((o) => o.value);
    expect(valeurs).toEqual(["1000", "2000", "3000", "5000", "10000", "20000"]);
  });
});

describe("page", () => {
  const page = () => {
    const p = new Preferences(defauts(), () => Promise.resolve());
    const lignes = ["apparence.animations", "apparence.contraste_bordures"].map((c) => new LigneReglage(c, sourcePreference(p, c)));
    const journal = new LigneReglage("journal.detail_octets", sourcePreference(p, "journal.detail_octets"));
    const pp = new PageParametres(
      [
        { id: "accessibilite", titre: "parametres.accessibilite", icone: "accessibility", contenu: h("div", {}, ...lignes.map((l) => l.element)), lignes },
        { id: "journal", titre: "parametres.journal", icone: "document_text", contenu: h("div", {}, journal.element), lignes: [journal] },
      ],
      { quitter: () => undefined, changerSection: (_id, suite) => suite(), annuler: () => undefined, toutReinitialiser: () => undefined },
    );
    document.body.append(pp.element);
    pp.ouvrir("accessibilite");
    return pp;
  };
  const sections = (pp: PageParametres) => [...pp.element.querySelectorAll<HTMLElement>("section.section-parametres")].filter((s) => !s.hidden).map((s) => s.dataset.section);

  it("une section à la fois, la recherche traverse toutes les sections", () => {
    const pp = page();
    expect(sections(pp)).toEqual(["accessibilite"]);
    const recherche = pp.element.querySelector<HTMLInputElement>("#recherche-parametres");
    if (!recherche) throw new Error("recherche absente");
    recherche.value = "octets";
    recherche.dispatchEvent(new Event("input"));
    expect(sections(pp)).toEqual(["journal"]);
    recherche.value = "ANIMATION"; // sans accents ni majuscules
    recherche.dispatchEvent(new Event("input"));
    expect(sections(pp)).toEqual(["accessibilite"]);
    const visibles = [...pp.element.querySelectorAll<HTMLElement>(".ligne-parametre")].filter((l) => !l.hidden).map((l) => l.dataset.cle);
    expect(visibles).toEqual(["apparence.animations"]);
    recherche.value = "zzz";
    recherche.dispatchEvent(new Event("input"));
    expect(sections(pp)).toEqual([]);
    expect(pp.element.querySelector(".parametres-contenu > p")?.textContent).toContain("zzz");
  });
});

describe("dialogue de confirmation", () => {
  it("modal, focus sur « Annuler », réponse selon le bouton", async () => {
    const r1 = confirmer({ titre: "T", message: "a\n\nb", action: "Effacer", info: "info.vider_journal", danger: true });
    const d = document.querySelector("dialog");
    expect(d?.open).toBe(true);
    expect(d?.querySelectorAll("#texte-confirmation p")).toHaveLength(2);
    expect(document.activeElement?.textContent).toBe("Annuler");
    (document.activeElement as HTMLButtonElement).click();
    expect(await r1).toBe(false);
    const r2 = confirmer({ titre: "T", message: "m", action: "Effacer", info: "info.vider_journal" });
    [...document.querySelectorAll<HTMLButtonElement>("dialog button")].find((b) => b.textContent === "Effacer")?.click();
    expect(await r2).toBe(true);
    expect(document.querySelector("dialog")).toBeNull();
  });
});
