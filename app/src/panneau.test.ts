// Le tableau choisi : Sierre reste celui de la 0.7.0 (données et dessin), et
// toute autre disposition donne ses modules, ses listes et sa grille.

import { afterEach, describe, expect, it } from "vitest";
import sierre from "../donnees-test/panneau_sierre.json";
import { TYPES_DESSINES, vueSansTextes, vueValbourg } from "../donnees-test/fictifs";
import { definirLangue } from "./i18n";
import type { Mesureur } from "./palettes/ajuster";
import { filtrerEntrees } from "./palettes/filtre";
import { geometrie, planPalette, planTableau, rapport } from "./palettes/rendu";
import { Panneau, changerPanneau, nomPalette, vueSierre } from "./panneau";
import { CHAMPS } from "./tables";

const px = (p: string) => Number(/(\d+)px/.exec(p)?.[1] ?? 0);
const factice: Mesureur = { largeur: (texte, p) => texte.length * 0.6 * px(p), interligne: (p) => 1.15 * px(p) };

afterEach(() => {
  changerPanneau(vueSierre());
  definirLangue("fr");
});

describe("Sierre, inchangé", () => {
  it("la vue reconstruite des tables est celle que rend le Rust", () => {
    // cle_ordre : empreinte calculée par le Rust seul
    expect({ ...vueSierre(), cle_ordre: null }).toMatchObject({ ...(sierre as object), cle_ordre: null });
  });

  it("dessin identique à celui de la 0.7.0, plaque de voie à part (empreinte)", async () => {
    // empreinte calculée avec le rendu de la 0.8.2, resté celui de la 0.7.0, sans
    // les ordres entre le boîtier et la séparation : la plaque a été redessinée
    // d'après la vraie (rendu.test.ts)
    let tout = "";
    for (const [w, h] of [[900, 260], [1050, 259], [487, 120]] as const) {
      for (let k = -1; k <= 61; k++) {
        const pos = CHAMPS.map((c, i) => (k === 61 && i === 2 ? null : k < 0 ? -1 : (k + i) % c.positions));
        const ordres = planTableau(factice, w, h, pos);
        tout += JSON.stringify([ordres[0], ...ordres.slice(ordres.findIndex((o) => o.type === "ligne"))]);
      }
    }
    const octets = new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(tout)));
    expect([...octets].map((b) => b.toString(16).padStart(2, "0")).join("")).toBe("04b42afb9b51311a3f94826e5436b00ddfc9d33ec154878937f43f23141d2d93");
  });
});

describe("tous les types dessinés", () => {
  it("18 types ont une disposition", () => {
    expect(TYPES_DESSINES).toHaveLength(18);
  });

  it.each(TYPES_DESSINES)("%s : chaque module dans le boîtier", (type) => {
    const p = new Panneau(vueSansTextes(type));
    const h = 300;
    const w = Math.round(h * rapport(p));
    const ordres = planTableau(factice, w, h, p.modules.map((_, i) => i), p);
    for (const o of ordres) {
      if (o.type !== "rect") continue;
      expect(o.x).toBeGreaterThanOrEqual(-0.5);
      expect(o.y).toBeGreaterThanOrEqual(-0.5);
      expect(o.x + o.w).toBeLessThanOrEqual(w + 0.5);
      expect(o.y + o.h).toBeLessThanOrEqual(h + 0.5);
    }
    // sans textes : le numéro de chaque palette est écrit
    const ecrits = ordres.filter((o) => o.type === "texte").map((o) => (o.type === "texte" ? o.texte : ""));
    for (let i = 0; i < p.modules.length; i++) expect(ecrits).toContain(`#${i}`);
  });

  it.each(TYPES_DESSINES)("%s : élargi, il prend toute la largeur sans changer de hauteur ni chevaucher ses modules", (type) => {
    const p = new Panneau(vueSansTextes(type));
    for (const [w, h] of [[1068, 125], [1068, 204], [1888, 252], [1888, 400]] as const) {
      const [normal, large] = [geometrie(w, h, p), geometrie(w, h, p, true)];
      expect(large.boitier.x).toBeCloseTo(1);
      expect(large.boitier.w).toBeCloseTo(w - 2);
      expect(large.s).toBe(normal.s);
      expect(large.sx).toBeGreaterThanOrEqual(large.s - 1e-9);
      // les cases à cliquer sont exactement les palettes dessinées
      const rects = planTableau(factice, w, h, p.modules.map(() => null), p, true).filter((o) => o.type === "rect");
      large.modules.forEach((z, i) => {
        expect(rects.some((o) => o.type === "rect" && o.x === z.x && o.y === z.y && o.w === z.w && o.h === z.h)).toBe(true);
        expect(z.x + z.w).toBeLessThanOrEqual(w);
        for (const y of large.modules.slice(i + 1)) {
          const separes = z.x + z.w <= y.x + 0.01 || y.x + y.w <= z.x + 0.01 || z.y + z.h <= y.y + 0.01 || y.y + y.h <= z.y + 0.01;
          expect(separes).toBe(true);
        }
      });
    }
  });
});

describe("palettes d'un tableau importé", () => {
  it("nom : zone gauche, texte et cartouche", () => {
    expect(nomPalette({ zone_gauche: "L 3", texte: "", cartouche: null })).toBe("L 3");
    expect(nomPalette({ zone_gauche: "RX", texte: "Montclair", cartouche: "Nuit" })).toBe("RX Montclair Nuit");
  });

  it("une ligne « L 3 » a un nom et se trouve avec ou sans espace", () => {
    const p = changerPanneau(vueValbourg());
    expect(p.texte("categorie", 4)).toBe("L 3");
    for (const q of ["L3", "l 3", "L 3"]) expect(filtrerEntrees(p.entrees("categorie"), q)[0]?.position, q).toBe(4);
  });

  it("une palette sans texte connu se montre et se choisit par son numéro", () => {
    const p = changerPanneau(vueValbourg());
    expect(p.texte("categorie", 40)).toBe("n° 40");
    expect(p.entrees("categorie").map((e) => e.legende)).toContain("#40");
  });

  it("zone gauche aux couleurs données, noire sur blanc sinon", () => {
    const p = changerPanneau(vueValbourg());
    const couleurs = (pos: number) => planPalette(factice, 0, 0, 300, 57, "categorie", pos, p).flatMap((o) => (o.type === "rect" ? [o.fond] : o.type === "texte" ? [o.couleur] : []));
    expect(couleurs(4)).toEqual(expect.arrayContaining(["#f39200", "#000000"]));
    const v = vueValbourg();
    const l3 = v.palettes["categorie"]?.[4];
    if (!l3) throw new Error("palette absente");
    l3.zone_gauche_fond = l3.zone_gauche_texte = null;
    const sans = planPalette(factice, 0, 0, 300, 57, "categorie", 4, new Panneau(v));
    expect(sans.some((o) => o.type === "rect" && /^#f{3,6}$/i.test(o.fond))).toBe(true);
  });

  it("« Maintenant » : la palette valable avant l'obsolète ; aucune : null", () => {
    const v = vueValbourg();
    const h = v.palettes["heure"];
    if (!h?.[7] || !h[30]) throw new Error("heure absente");
    h[30] = { ...h[7], position: 30 };
    v.obsoletes["heure"] = [7];
    const p = new Panneau(v);
    expect(p.positionNombre("heure", 7)).toBe(30);
    expect(p.positionNombre("heure", 29)).toBeNull();
    expect(new Panneau(vueSansTextes("P5(3)")).premier("heure")).toBeNull();
  });

  it("résumé : seulement les modules qui montrent quelque chose", () => {
    const p = changerPanneau(vueValbourg());
    expect(p.resume(p.neutres())).toBe("");
    expect(p.resume(p.modules.map((m) => (m.cle === "destination" ? 2 : m.neutre))).replace(/\s/g, " ")).toBe("Destination : Rivebelle");
    expect(p.textesBini()).toBe("Accès interdit · merci");
  });
});
