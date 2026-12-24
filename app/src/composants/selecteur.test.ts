// @vitest-environment happy-dom
// Sélecteur de palettes : clavier et recherche (TestInterface,
// test_selecteur_recherche_et_clavier de test_fia_gui.py). Mesure factice : le
// dessin sur canvas n'existe pas sous happy-dom.

import { beforeEach, describe, expect, it } from "vitest";
import type { Mesureur } from "../palettes/ajuster";
import { neutre } from "../tables";
import { calqueOuvert } from "./calques";
import { ListePalettes, SelecteurPalette } from "./selecteur";

const factice: Mesureur = { largeur: (t) => t.length * 7, interligne: () => 14 };

function touche(key: string) {
  return { key, preventDefault: () => undefined };
}

describe("sélecteur de palettes", () => {
  let liste: ListePalettes;
  let sel: SelecteurPalette;
  let changements: number;

  beforeEach(() => {
    document.body.replaceChildren();
    changements = 0;
    liste = new ListePalettes(factice);
    sel = new SelecteurPalette("destination", factice, liste, () => changements++);
    document.body.append(sel.bouton);
  });

  it("neutre au départ ; nom accessible = module + texte de la palette (V21)", () => {
    expect(sel.position).toBe(neutre("destination"));
    expect(sel.bouton.getAttribute("aria-label")).toBe("Destination : (neutre) (n° 61)");
  });

  it("une lettre tapée ouvre la liste et devient la recherche ; Entrée choisit", () => {
    sel.bouton.dispatchEvent(new KeyboardEvent("keydown", { key: "L", bubbles: true }));
    expect(calqueOuvert()).toBe(liste.element);
    expect(liste.recherche.value).toBe("L");
    liste.taper("laus");
    expect(liste.visibles[0]?.position).toBe(26);
    liste.touche(touche("Enter"));
    expect(sel.position).toBe(26);
    expect(changements).toBe(1);
    expect(calqueOuvert()).toBeNull();
    expect(sel.bouton.getAttribute("aria-label")).toBe("Destination : Lausanne (n° 26)");
    expect(sel.bouton.textContent).toContain("#26"); // numéro présent, masqué par défaut (CSS)
  });

  it("↓ ↑ Pg↓ déplacent le surlignage, Tab choisit, Échap ferme sans changer", () => {
    sel.bouton.click();
    expect(liste.surligne).toBe(0); // neutre en tête, choix actuel
    liste.touche(touche("ArrowDown"));
    liste.touche(touche("ArrowDown"));
    expect(liste.surligne).toBe(2);
    liste.touche(touche("PageDown"));
    expect(liste.surligne).toBe(10);
    liste.touche(touche("ArrowUp"));
    liste.touche(touche("Tab"));
    expect(sel.position).toBe(liste.visibles[9]?.position);
    sel.bouton.click();
    liste.touche(touche("ArrowDown"));
    liste.touche(touche("Escape"));
    expect(calqueOuvert()).toBeNull();
    expect(changements).toBe(1);
  });

  it("un 2e clic sur le bouton referme la liste", () => {
    sel.bouton.click();
    expect(calqueOuvert()).toBe(liste.element);
    sel.bouton.click();
    expect(calqueOuvert()).toBeNull();
  });

  it("recherche sans résultat : « Aucune palette »", () => {
    sel.bouton.click();
    liste.taper("zzzz");
    expect(liste.visibles).toHaveLength(0);
    expect(liste.element.textContent).toContain("Aucune palette");
  });

  it("module absent (@) proposé dans la liste", () => {
    sel.bouton.click();
    liste.taper("@");
    liste.touche(touche("Enter"));
    expect(sel.position).toBe(-1);
  });
});
