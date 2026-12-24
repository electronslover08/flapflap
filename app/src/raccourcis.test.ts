// @vitest-environment happy-dom
// Raccourcis clavier : répartiteur pur (touche + contexte -> action), contrôle
// utilisable ; textes des raccourcis dans les quatre langues.

import { describe, expect, it } from "vitest";
import { h } from "./dom";
import { RACCOURCIS, action, utilisable, type Contexte, type Touche } from "./raccourcis";

const dicos = import.meta.glob<Record<string, unknown>>("../i18n/*.json", { import: "default", eager: true });

const libre: Contexte = { dialogue: false, liste: false, parametres: false };

function touche(key: string, mods: Partial<Touche> = {}): Touche {
  const code = /^\d$/.test(key) ? `Digit${key}` : key.length === 1 ? `Key${key.toUpperCase()}` : key;
  return { key, code, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, repeat: false, ...mods };
}
const ctrl = (key: string, mods: Partial<Touche> = {}) => touche(key, { ctrlKey: true, ...mods });

describe("raccourcis", () => {
  it("les sept raccourcis", () => {
    expect(action(ctrl("Enter"), libre)).toBe("envoyer");
    expect(action(ctrl("l"), libre)).toBe("lire");
    expect(action(ctrl("j"), libre)).toBe("journal");
    expect(action(ctrl(","), libre)).toBe("parametres");
    expect(action(touche("F1"), libre)).toBe("aide");
    expect(action(ctrl("1"), libre)).toBe("vue-affichage");
    expect(action(ctrl("2"), libre)).toBe("vue-modules");
    // Verr. Maj : lettre majuscule sans Maj
    expect(action(ctrl("L"), libre)).toBe("lire");
  });

  it("chiffres par position : AZERTY (« & », « é ») et pavé numérique", () => {
    expect(action(ctrl("&", { code: "Digit1" }), libre)).toBe("vue-affichage");
    expect(action(ctrl("é", { code: "Digit2" }), libre)).toBe("vue-modules");
    expect(action(ctrl("1", { code: "Numpad1" }), libre)).toBe("vue-affichage");
    // frappe sans code (SendKeys, clavier visuel) : repli sur le caractère
    expect(action(ctrl("2", { code: "" }), libre)).toBe("vue-modules");
  });

  it("modificateurs en plus : rien (AltGr = Ctrl+Alt, Maj, Windows, répétition)", () => {
    expect(action(ctrl("l", { altKey: true }), libre)).toBeNull();
    expect(action(ctrl("2", { altKey: true }), libre)).toBeNull();
    expect(action(ctrl("l", { shiftKey: true }), libre)).toBeNull();
    expect(action(ctrl("Enter", { metaKey: true }), libre)).toBeNull();
    expect(action(touche("F1", { shiftKey: true }), libre)).toBeNull();
    expect(action(ctrl("Enter", { repeat: true }), libre)).toBeNull();
    expect(action(touche("Enter"), libre)).toBeNull();
    expect(action(touche("l"), libre)).toBeNull();
  });

  it("dialogue modal ou liste ouverte : aucun raccourci", () => {
    for (const c of [{ ...libre, dialogue: true }, { ...libre, liste: true }]) {
      for (const t of [ctrl("Enter"), ctrl("l"), ctrl("j"), ctrl(","), touche("F1"), ctrl("1")]) expect(action(t, c)).toBeNull();
    }
  });

  it("page Paramètres : seulement la refermer et le journal", () => {
    const c = { ...libre, parametres: true };
    expect(action(ctrl(","), c)).toBe("parametres");
    expect(action(ctrl("j"), c)).toBe("journal");
    for (const t of [ctrl("Enter"), ctrl("l"), touche("F1"), ctrl("1"), ctrl("2")]) expect(action(t, c)).toBeNull();
  });

  it("touches du navigateur bloquées partout, répétition et dialogues compris", () => {
    const touches = [
      touche("F5"), ctrl("r"), ctrl("R", { shiftKey: true }), ctrl("F5"), touche("F5", { shiftKey: true }), touche("BrowserRefresh"),
      ctrl("f"), touche("F3"), ctrl("g"), ctrl("p"), ctrl("s"), ctrl("u"), touche("F7"),
      touche("ArrowLeft", { altKey: true }), touche("ArrowRight", { altKey: true }), touche("BrowserBack"),
    ];
    for (const c of [libre, { ...libre, dialogue: true }, { ...libre, liste: true }, { ...libre, parametres: true }]) {
      for (const t of touches) expect(action(t, c), t.key).toBe("bloquer");
      expect(action(touche("F5", { repeat: true }), c)).toBe("bloquer");
    }
  });

  it("édition et navigation laissées au navigateur", () => {
    for (const t of [ctrl("c"), ctrl("v"), ctrl("x"), ctrl("a"), ctrl("z"), ctrl("y"), touche("ArrowLeft"), touche("Tab"), touche("Escape"), touche("F2"), touche("F4")]) {
      expect(action(t, libre), t.key).toBeNull();
    }
  });

  it("contrôle utilisable : actif, dans le document, dans aucune partie cachée", () => {
    const b = h("button", { type: "button" });
    expect(utilisable(b)).toBe(false); // hors du document
    const parent = h("div", {}, b);
    document.body.append(parent);
    expect(utilisable(b)).toBe(true);
    b.disabled = true;
    expect(utilisable(b)).toBe(false);
    b.disabled = false;
    parent.hidden = true;
    expect(utilisable(b)).toBe(false);
    expect(utilisable(null)).toBe(false);
    parent.remove();
  });

  it("textes des raccourcis dans les quatre langues", () => {
    expect(Object.keys(dicos)).toHaveLength(4);
    for (const [fichier, d] of Object.entries(dicos)) {
      for (const r of Object.values(RACCOURCIS)) {
        for (const cle of [String(r.touches), String(r.libelle)]) expect(d[cle], `${fichier} ${cle}`).toBeTypeOf("string");
      }
    }
  });
});
