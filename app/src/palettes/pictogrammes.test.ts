// Pictogrammes écrits entre crochets dans le fichier d'un tableau. Tous les
// textes sont inventés.

import { describe, expect, it } from "vitest";
import { vueValbourg } from "../../donnees-test/fictifs";
import { trace } from "../icones/icones";
import { Panneau } from "../panneau";
import { tables } from "../tables";
import type { Mesureur } from "./ajuster";
import { filtrerEntrees } from "./filtre";
import { aDesSignes, sansCrochets } from "./pictogrammes";
import { planPalette, type Ordre } from "./rendu";

const px = (p: string) => Number(/(\d+)px/.exec(p)?.[1] ?? 0);
const factice: Mesureur = { largeur: (texte, p) => texte.length * 0.6 * px(p), interligne: (p) => 1.15 * px(p) };

/** Valbourg, avec ce texte sur la palette n° 5 de la destination. */
function valbourg(texte: string): Panneau {
  const v = vueValbourg();
  const l = v.palettes.destination ?? [];
  v.palettes.destination = l.map((p) => (p.position === 5 ? { ...p, connue: true, texte, zone_gauche: null, cartouche: null, oeil: false, italique: false } : p));
  return new Panneau(v);
}
const plan = (texte: string, w = 300, h = 57): Ordre[] => planPalette(factice, 0, 0, w, h, "destination", 5, valbourg(texte)).slice(2);
const mots = (o: Ordre[]) => o.flatMap((x) => (x.type === "texte" ? [x.texte] : []));
const pictos = (o: Ordre[]) => o.flatMap((x) => (x.type === "picto" ? [x] : []));

describe("pictogrammes des palettes", () => {
  it("dessine l'icône à la place du mot, entre les deux textes", () => {
    const o = plan("Val [avion] Mont");
    expect(mots(o)).toEqual(["Val ", " Mont"]);
    const [p] = pictos(o);
    expect(p?.trace).toBe(trace("airplane_filled"));
    const [avant, apres] = o.filter((x) => x.type === "texte");
    if (!p || avant?.type !== "texte" || apres?.type !== "texte") throw new Error("ordres attendus");
    const fin = avant.x + factice.largeur(avant.texte, avant.police);
    // l'icône a une marge de 2 sur 20 : son dessin reste entre les deux textes
    expect(p.x + p.cote * 0.1).toBeGreaterThanOrEqual(fin - 0.01);
    expect(p.x + p.cote * 0.9).toBeLessThanOrEqual(apres.x + 0.01);
    expect(p.y + p.cote / 2).toBeCloseTo(57 / 2);
    expect(p.couleur).toBe(avant.couleur);
  });

  it("connaît les six signes simples ; deux lits superposés pour les couchettes", () => {
    for (const [signe, icone] of [["avion", "airplane_filled"], ["autobus", "vehicle_bus_filled"], ["restaurant", "food_filled"], ["voiture", "vehicle_car_filled"], ["voiture-lits", "bed_filled"]] as const) {
      expect(pictos(plan(`[${signe}]`)).map((x) => x.trace), signe).toEqual([trace(icone)]);
      expect(mots(plan(`[${signe}]`))).toEqual([]);
    }
    const lits = pictos(plan("[couchettes]"));
    expect(lits.map((x) => x.trace)).toEqual([trace("bed_filled"), trace("bed_filled")]);
    expect(lits[1]!.y).toBeGreaterThan(lits[0]!.y);
  });

  it("montre le mot d'un autre signe sans crochets, plus petit que le texte", () => {
    const o = plan("Ligne [logo Z] Mont");
    expect(mots(o)).toEqual(["Ligne ", "logo Z", " Mont"]);
    expect(pictos(o)).toEqual([]);
    const [texte, signe] = o.flatMap((x) => (x.type === "texte" ? [px(x.police)] : []));
    expect(signe).toBeLessThan(texte!);
  });

  it("reste dans la palette, sur une ou deux lignes", () => {
    const long = "Grand Valbourg par Montclair [voiture-lits] [couchettes] secteur Z";
    for (const texte of ["[avion]", "Val [avion] Mont", long, "Ici [restaurant]", "[MARQUE]"]) {
      // comme un texte simple, un texte long ne descend pas sous 7 pt
      for (const [w, h] of texte === long ? ([[300, 57]] as const) : ([[300, 57], [158, 30], [120, 23]] as const)) {
        const o = plan(texte, w, h);
        for (const x of o) {
          if (x.type === "picto") {
            expect(x.x + x.cote * 0.1, texte).toBeGreaterThanOrEqual(0);
            expect(x.x + x.cote * 0.9, texte).toBeLessThanOrEqual(w);
            expect(x.y + x.cote * 0.1, texte).toBeGreaterThanOrEqual(0);
            expect(x.y + x.cote * 0.9, texte).toBeLessThanOrEqual(h);
          }
        }
        expect(mots(o).join("")).not.toMatch(/[[\]\ue000-\uf8ff]/);
      }
    }
    const lignes = new Set(plan("Grand Valbourg par Montclair [avion] secteur Z").flatMap((x) => (x.type === "texte" ? [x.y] : [])));
    expect(lignes.size).toBe(2);
  });

  it("garde le mot dans le nom et la recherche", () => {
    const p = valbourg("Val [avion] Mont");
    expect(p.texte("destination", 5)).toBe("Val [avion] Mont");
    expect(filtrerEntrees(p.entrees("destination"), "avion")[0]?.position).toBe(5);
    expect(filtrerEntrees(p.entrees("destination"), "val avion mont")[0]?.position).toBe(5);
    expect(sansCrochets("[logo Z] 3")).toBe("logo Z 3");
  });

  it("aucune palette de Sierre n'est concernée", () => {
    for (const palettes of Object.values(tables.palettes)) for (const p of palettes) expect(aDesSignes(p.texte), p.texte).toBe(false);
  });
});
