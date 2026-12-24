// Calculs de couleur : valeurs connues, calculées à la main ou publiées.

import { describe, expect, it } from "vitest";
import { BLANC, NOIR, contraste, contrasteAffiche, corrigerContraste, decaler, hexVersOklch, melanger, noirOuBlanc, oklchVersHex } from "./couleur";

describe("contraste WCAG 2.x", () => {
  it("noir sur blanc = 21:1, couleur sur elle-même = 1:1", () => {
    expect(contraste(NOIR, BLANC)).toBeCloseTo(21, 10);
    expect(contraste("#123456", "#123456")).toBeCloseTo(1, 10);
  });

  it("#767676 sur blanc ≈ 4,54:1 (le gris le plus clair à 4,5:1)", () => {
    expect(contraste("#767676", BLANC)).toBeCloseTo(4.54, 2);
    expect(contrasteAffiche("#777777", BLANC)).toBeLessThan(4.5);
  });

  it("affiché arrondi vers le bas : jamais 4,50 pour 4,499", () => {
    expect(contrasteAffiche("#767676", BLANC)).toBe(4.54);
  });
});

describe("OKLCH", () => {
  it("rouge sRGB : L 0,62796, C 0,25768, h 29,23° (valeurs publiées, CSS Color 4)", () => {
    const o = hexVersOklch("#ff0000");
    expect(o.l).toBeCloseTo(0.62796, 4);
    expect(o.c).toBeCloseTo(0.25768, 4);
    expect(o.h).toBeCloseTo(29.2339, 2);
  });

  it("blanc et noir : chroma nulle", () => {
    expect(hexVersOklch(BLANC).l).toBeCloseTo(1, 4);
    expect(hexVersOklch(BLANC).c).toBeLessThan(1e-4);
    expect(hexVersOklch(NOIR).l).toBeCloseTo(0, 6);
  });

  it("aller-retour sans perte", () => {
    for (const c of ["#005fb8", "#60cdff", "#bd93f9", "#c42b1c", "#0f7b0f", "#fce100"]) expect(oklchVersHex(hexVersOklch(c))).toBe(c);
  });

  it("hors gamut : chroma réduite, luminosité et teinte gardées", () => {
    const o = { l: 0.9, c: 0.4, h: 140 };
    const c = hexVersOklch(oklchVersHex(o));
    expect(c.l).toBeCloseTo(0.9, 2);
    expect(Math.abs(c.h - 140)).toBeLessThan(2);
    expect(c.c).toBeLessThan(0.4);
  });

  it("décaler ne change que la luminosité", () => {
    const a = hexVersOklch("#005fb8");
    const b = hexVersOklch(decaler("#005fb8", 0.1));
    expect(b.l - a.l).toBeCloseTo(0.1, 2);
    expect(Math.abs(b.h - a.h)).toBeLessThan(1.5);
  });
});

describe("corrections", () => {
  it("mélange sRGB : #005fb8 à 90 % sur #f3f3f3 = #186ebe (calcul à la main)", () => {
    // r 0×0,9 + 243×0,1 = 24,3 ; v 95×0,9 + 24,3 = 109,8 ; b 184×0,9 + 24,3 = 189,9
    expect(melanger("#005fb8", "#f3f3f3", 0.9)).toBe("#186ebe");
  });

  it("une couleur qui passe déjà est gardée telle quelle", () => {
    expect(corrigerContraste("#005fb8", BLANC, 4.5)).toBe("#005fb8");
  });

  it("Dracula : « Comment » #6272A4 sur #282A36 (3,02:1) devient lisible, même teinte", () => {
    expect(contrasteAffiche("#6272a4", "#282a36")).toBe(3.02); // 3,0299 : affiché arrondi vers le bas
    const c = corrigerContraste("#6272a4", "#282a36", 4.5);
    expect(c).not.toBeNull();
    expect(contraste(c ?? "", "#282a36")).toBeGreaterThanOrEqual(4.5);
    expect(Math.abs(hexVersOklch(c ?? "").h - hexVersOklch("#6272a4").h)).toBeLessThan(2);
    // le plus petit changement : un peu plus et ça passe encore, un peu moins non
    expect(contraste(decaler(c ?? "", -0.01), "#282a36")).toBeLessThan(4.5);
  });

  it("impossible : null (aucune luminosité ne donne 21:1 sur un gris moyen)", () => {
    expect(corrigerContraste("#808080", "#808080", 21)).toBeNull();
  });

  it("noir ou blanc selon le fond", () => {
    expect(noirOuBlanc("#ffff00")).toBe(NOIR);
    expect(noirOuBlanc("#2d327d")).toBe(BLANC);
  });
});
