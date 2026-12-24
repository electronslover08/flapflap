import { describe, expect, it } from "vitest";
import cas from "../../donnees-test/cas_python.json";
import { tables, type Cle } from "../tables";
import { filtrerEntrees, normaliser } from "./filtre";

interface CasFiltre {
  normaliser: { texte: string; normalise: string }[];
  filtres: Record<Cle, { requete: string; positions: number[] }[]>;
}
const filtre = (cas as unknown as { filtre: CasFiltre }).filtre;

describe("recherche dans les palettes (valeurs de fia_gui.py)", () => {
  it("normalise comme Python (accents, majuscules, espaces)", () => {
    expect(filtre.normaliser.length).toBeGreaterThan(10);
    for (const c of filtre.normaliser) expect(normaliser(c.texte), c.texte).toBe(c.normalise);
  });

  it("filtre et ordonne comme Python, pour chaque champ et chaque requête", () => {
    let n = 0;
    for (const [cle, liste] of Object.entries(filtre.filtres) as [Cle, CasFiltre["filtres"][Cle]][]) {
      for (const c of liste) {
        const obtenu = filtrerEntrees(tables.entrees[cle], c.requete).map((e) => e.position);
        expect(obtenu, `${cle} « ${c.requete} »`).toEqual(c.positions);
        n++;
      }
    }
    expect(n).toBeGreaterThan(300);
  });

  it("« laus » trouve Lausanne en premier", () => {
    const r = filtrerEntrees(tables.entrees.destination, "Laus");
    expect(r[0]?.position).toBe(26);
  });
});
