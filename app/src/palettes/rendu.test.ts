import { describe, expect, it } from "vitest";
import { tables, positionMinute, textePosition, largeurPalette, POSITION_ABSENTE, CHAMPS } from "../tables";
import { ajuster, couperEnDeux, police, type Mesureur } from "./ajuster";
import { planPalette, planTableau, type Ordre } from "./rendu";

/** Mesure factice : 0,6 em par caractère, interligne 1,15 em. */
const factice: Mesureur = {
  largeur: (texte, p) => texte.length * 0.6 * px(p),
  interligne: (p) => 1.15 * px(p),
};
function px(p: string): number {
  return Number(/(\d+)px/.exec(p)?.[1] ?? 0);
}

const textes = (o: Ordre[]) => o.filter((x) => x.type === "texte").map((x) => (x.type === "texte" ? x.texte : ""));
const C = tables.couleurs;

describe("ajustement du texte", () => {
  it("coupe en deux lignes équilibrées", () => {
    expect(couperEnDeux("Perturbation de trafic Ecouter les annonces")).toBe("Perturbation de trafic\nEcouter les annonces");
    expect(couperEnDeux("Lausanne")).toBe("Lausanne");
  });

  it("garde la plus grande police qui tient", () => {
    const a = ajuster(factice, "Sion", 300, 40, 18, false);
    expect(a.texte).toBe("Sion");
    expect(a.taille).toBe(18);
    expect(a.police).toBe(police(18, false));
  });

  it("passe sur deux lignes quand une seule deviendrait trop petite", () => {
    const long = "Faire attention au changement de voie";
    const a = ajuster(factice, long, 150, 40, 18, false);
    expect(a.texte).toContain("\n");
    for (const l of a.texte.split("\n")) expect(factice.largeur(l, a.police)).toBeLessThanOrEqual(150);
  });

  it("ne descend pas sous 7 pt", () => {
    expect(ajuster(factice, "x".repeat(200), 20, 10, 18, false).taille).toBe(7);
  });
});

describe("palettes (liste SER, page 3)", () => {
  const h = 30;
  const w = largeurPalette("categorie", h);

  it("neutre : fond bleu CFF, pli, aucun texte", () => {
    const o = planPalette(factice, 0, 0, w, h, "categorie", 61);
    expect(o).toHaveLength(2);
    expect(o[0]).toMatchObject({ type: "rect", fond: C.bleu_cff });
    expect(o[1]).toMatchObject({ type: "ligne" });
  });

  it("couleurs Rem : EC rouge et logo italique, « Ne montez pas » en jaune", () => {
    const ec = planPalette(factice, 0, 0, w, h, "categorie", 3);
    expect(ec[0]).toMatchObject({ fond: C.rouge_cff });
    const t = ec.find((x) => x.type === "texte");
    expect(t).toMatchObject({ texte: "EC", couleur: C.blanc, aligne: "left" });
    expect(t?.type === "texte" && t.police.startsWith("italic")).toBe(true);
    const nm = planPalette(factice, 0, 0, w, h, "categorie", 20);
    expect(nm[0]).toMatchObject({ fond: C.bleu_cff });
    expect(nm.find((x) => x.type === "texte")).toMatchObject({ couleur: C.jaune });
  });

  it("œil dessiné (pas d'emoji) pour Regio, RX, Direct, Schnellzug", () => {
    for (const p of [14, 16, 18, 44]) {
      const o = planPalette(factice, 0, 0, w, h, "categorie", p);
      expect(o.filter((x) => x.type === "ovale"), String(p)).toHaveLength(3);
      expect(textes(o).join("")).not.toContain(tables.oeil);
    }
  });

  it("R Regio : zone blanche « R », TGV Lyria : cartouche gris", () => {
    const r = planPalette(factice, 0, 0, w, h, "categorie", 29);
    expect(r.some((x) => x.type === "rect" && x.fond === C.blanc)).toBe(true);
    expect(textes(r)).toEqual(["R", "Regio"]);
    const l = planPalette(factice, 0, 0, w, h, "categorie", 31);
    expect(textes(l)).toEqual(["Lyria", "TGV"]);
  });

  it("module absent : hachures et « @ » seul, neutre en langue (K2)", () => {
    const large = planPalette(factice, 0, 0, w, h, "destination", POSITION_ABSENTE);
    expect(large[0]).toMatchObject({ hachure: true });
    expect(textes(large)).toEqual(["@"]);
    const etroit = planPalette(factice, 0, 0, largeurPalette("heure", h), h, "heure", POSITION_ABSENTE);
    expect(textes(etroit)).toEqual(["@"]);
  });

  it("heure et minute centrées, avec leur point", () => {
    const o = planPalette(factice, 0, 0, largeurPalette("heure", h), h, "heure", 14);
    expect(o.find((x) => x.type === "texte")).toMatchObject({ texte: "14.", aligne: "center" });
  });

  it("position inconnue (code R2 illisible) : palette vide", () => {
    expect(planPalette(factice, 0, 0, w, h, "via1", null)).toHaveLength(2);
  });

  it("chaque position de chaque champ se dessine, texte dans la case", () => {
    for (const c of CHAMPS) {
      const lw = largeurPalette(c.cle, 40);
      for (let p = 0; p < c.positions; p++) {
        for (const o of planPalette(factice, 0, 0, lw, 40, c.cle, p)) {
          if (o.type === "texte" && o.aligne === "left" && o.police.includes("bold")) {
            const large = Math.max(...o.texte.split("\n").map((l) => factice.largeur(l, o.police)));
            expect(o.x + large, `${c.cle} #${p}`).toBeLessThanOrEqual(lw + 1);
          }
        }
      }
    }
  });
});

describe("face du tableau (liste SER, page 2)", () => {
  it("plaque de voie 3, 8 modules, disposition SER", () => {
    const positions = CHAMPS.map((c) => c.positions - 1);
    positions[7] = 26;
    const o = planTableau(factice, 900, 260, positions);
    expect(textes(o)).toContain("3");
    // ni titre ni fond autour du boîtier : le premier ordre est le boîtier (C9)
    expect(o[0]).toMatchObject({ type: "rect", fond: "#0d0e11" });
    expect(textes(o)).toContain("Lausanne");
    const palettes = o.filter((x) => x.type === "rect" && x.trait === C.noir);
    expect(palettes).toHaveLength(8);
    // colonne de droite alignée : catégorie, remarque, destination au même x
    const xs = palettes.map((p) => (p.type === "rect" ? Math.round(p.x) : 0));
    expect(new Set([xs[3], xs[5], xs[7]]).size).toBe(1);
    expect(xs[0]).toBeLessThan(xs[1] ?? 0); // heure avant minute
  });
});

describe("tables", () => {
  it("rouleau des minutes et textes", () => {
    expect([positionMinute(0), positionMinute(31), positionMinute(59), positionMinute(30)]).toEqual([30, 0, 28, 60]);
    expect(textePosition("destination", 26)).toBe("Lausanne");
    expect(textePosition("destination", 61)).toBe("(neutre)");
    expect(textePosition("destination", 43)).toBe("(palette vide)");
    expect(textePosition("via1", POSITION_ABSENTE)).toBe("(module absent)");
  });

  it("proportions des modules (150 / 350 / 738 mm)", () => {
    expect([largeurPalette("heure", 30), largeurPalette("retard", 30), largeurPalette("destination", 30)]).toEqual([32, 75, 158]);
  });
});
