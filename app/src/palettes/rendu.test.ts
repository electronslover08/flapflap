import { describe, expect, it } from "vitest";
import { TYPES_DESSINES, vueSansTextes } from "../../donnees-test/fictifs";
import { Panneau, definirMotsVoie, vueSierre } from "../panneau";
import { tables, positionMinute, textePosition, largeurPalette, POSITION_ABSENTE, CHAMPS } from "../tables";
import { ajuster, couperEnDeux, police, type Mesureur } from "./ajuster";
import type { PanneauVue } from "../types";
import { geometrie, planPalette, planTableau, type Ordre } from "./rendu";

/** Mesure factice : 0,6 em par caractère, interligne 1,15 em. */
const factice: Mesureur = {
  largeur: (texte, p) => texte.length * 0.6 * px(p),
  interligne: (p) => 1.15 * px(p),
};
function px(p: string): number {
  return Number(/([\d.]+)px/.exec(p)?.[1] ?? 0);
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

describe("plaque de voie (cotes mesurées à Sierre)", () => {
  const P = tables.disposition.plaque_mm;
  /** Plaque dessinée : zone, cadre, textes, et px par mm. */
  const plaque = (sur: Partial<PanneauVue> = {}, w = 1600, h = 480, elargi = false, base = vueSierre()) => {
    const p = new Panneau({ ...base, ...sur });
    const o = planTableau(factice, w, h, null, p, elargi);
    const i = o.findIndex((x) => x.type === "cadre");
    const [zone, cadre] = [o[i - 1], o[i]];
    if (zone?.type !== "rect" || cadre?.type !== "cadre") throw new Error("pas de plaque");
    const suite = o.slice(i + 1, o.findIndex((x) => x.type === "ligne"));
    return { zone, cadre, textes: suite.flatMap((x) => (x.type === "texte" ? [x] : [])), g: geometrie(w, h, p, elargi), s: cadre.w / P.cote };
  };
  const corps = (police: string | undefined) => Number(/([\d.]+)px/.exec(police ?? "")?.[1]);

  it("zone bleue sur la hauteur des modules, cadre centré en largeur, 19 mm sous la première rangée", () => {
    for (const elargi of [false, true]) {
      const { zone, cadre, g, s } = plaque({}, 1600, 480, elargi);
      expect(s).toBeCloseTo(g.s, 6);
      expect(zone).toMatchObject({ fond: C.bleu_cff, y: g.ym });
      expect(zone.w).toBeCloseTo(420 * s, 6);
      const bas = Math.max(...g.modules.map((z) => z.y + z.h));
      expect(zone.y + zone.h).toBeCloseTo(bas, 6);
      expect(cadre.x + cadre.w / 2).toBeCloseTo(zone.x + zone.w / 2, 6);
      expect((cadre.y - g.ym) / s).toBeCloseTo(19, 6);
      expect([cadre.w / s, cadre.h / s, cadre.rayon / s, cadre.epaisseur / s].map((v) => Math.round(v * 10) / 10)).toEqual([226, 226, 14, 3.2]);
      expect(cadre.couleur).toBe(C.blanc);
    }
  });

  it("« Voie » et « 3 » blancs, à leur place", () => {
    const { cadre, textes, s } = plaque();
    const mm = textes.map((o) => [o.texte, (o.x - cadre.x) / s, (o.y - cadre.y) / s, corps(o.police) / s].map((v) => (typeof v === "number" ? Math.round(v * 10) / 10 : v)));
    expect(mm).toEqual([["Voie", 33, 48.5, 28.5], ["3", 113, 195.5, 180]]);
    expect(textes.every((o) => o.base && o.couleur === C.blanc && o.police.startsWith("bold "))).toBe(true);
    expect(textes.map((o) => o.aligne)).toEqual(["left", "center"]);
  });

  it("numéro long réduit à 180 mm, même ligne de base", () => {
    for (const voie of ["10", "1-2", "12-13A"]) {
      const { cadre, textes, s } = plaque({ voie });
      const n = textes[1];
      expect(n?.texte).toBe(voie);
      expect(factice.largeur(voie, n?.police ?? "") / s).toBeLessThanOrEqual(180.5);
      expect(((n?.y ?? 0) - cadre.y) / s).toBeCloseTo(195.5, 6);
    }
  });

  it("mot ou numéro inconnu : rien à sa place ; le mot ne se traduit pas", () => {
    expect(plaque({ mot_voie: null }).textes.map((o) => o.texte)).toEqual(["3"]);
    expect(plaque({ voie: null }).textes.map((o) => o.texte)).toEqual(["Voie"]);
    expect(plaque({ voie: null, mot_voie: null }).textes).toEqual([]);
    expect(plaque({ mot_voie: "Gleis" }).textes[0]?.texte).toBe("Gleis");
  });

  it("mot choisi à la main : devant celui de la gare, pour cette gare seulement ; vide : aucun mot", () => {
    const mots = (sur: Partial<PanneauVue> = {}) => plaque(sur).textes.map((o) => o.texte);
    try {
      definirMotsVoie({ "Sierre/Siders": "Gleis/Voie", Valbourg: "Binario" });
      expect(mots()).toEqual(["Gleis/Voie", "3"]);
      expect(mots({ gare: "Valbourg", mot_voie: null })).toEqual(["Binario", "3"]);
      expect(mots({ gare: "Hautepierre", mot_voie: "Gleis" })).toEqual(["Gleis", "3"]);
      definirMotsVoie({ "Sierre/Siders": "" });
      expect(mots()).toEqual(["3"]);
    } finally {
      definirMotsVoie({});
    }
  });

  it("tient dans la hauteur des modules de chaque type", () => {
    for (const type of TYPES_DESSINES) {
      const base = vueSansTextes(type);
      if (base.sans_plaque) continue;
      const { zone, cadre } = plaque({}, 1200, 400, false, base);
      expect(cadre.y + cadre.h, type).toBeLessThan(zone.y + zone.h);
    }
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
