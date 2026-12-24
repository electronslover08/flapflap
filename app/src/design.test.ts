// Règles du design system vérifiées sur les sources :
// - aucun style en ligne dans le code (tout passe par les feuilles, V24) ;
// - aucune couleur littérale hors des jeux de couleurs, du rendu des palettes
//   (objet réel, contrainte 3) et des icônes (contrainte 5 du lot 2 anticipée) ;
// - chaque icône nommée a son fichier SVG, et chaque fichier son nom.

import { describe, expect, it } from "vitest";
import { ICONES, trace } from "./icones/icones";

// Sources lues par Vite (?raw) : aucune dépendance à Node dans les tests.
const TS = import.meta.glob<string>("./**/*.ts", { query: "?raw", import: "default", eager: true });
const CSS = import.meta.glob<string>("./**/*.css", { query: "?raw", import: "default", eager: true });
const SVG = import.meta.glob<string>("./icones/svg/*.svg", { query: "?raw", import: "default", eager: true });

const rel = (f: string) => f.replace(/^\.\//, "");

/** Couleurs littérales : #rgb(a), #rrggbb(aa), fonctions de couleur, mots-clés nommés courants. */
const COULEUR = /#[0-9a-f]{3,8}\b|\b(?:rgba?|hsla?|hwb|lab|lch|oklab|oklch)\(|\b(?:black|white|red|green|blue|yellow|gray|grey|orange|purple|pink|cyan|magenta)\b/i;

/** Fichiers où une couleur littérale est permise (définitions, objet physique). */
const PERMIS = new Set([
  "palettes/rendu.ts",
  // calculs de couleur : noir et blanc y sont des constantes de calcul (contraste)
  "apparence/couleur.ts",
]);

describe("design system", () => {
  it("aucun style en ligne dans le code de l'interface", () => {
    for (const [f, texte] of Object.entries(TS)) {
      if (f.endsWith(".test.ts")) continue;
      expect(/\bstyle\s*:\s*["'`]/.test(texte), `${rel(f)} : propriété style en ligne`).toBe(false);
      expect(/setAttribute\(\s*["']style["']/.test(texte), `${rel(f)} : attribut style`).toBe(false);
      expect(/\.innerHTML\s*=/.test(texte), `${rel(f)} : innerHTML`).toBe(false);
    }
  });

  it("aucune couleur littérale hors des jeux de couleurs et du rendu des palettes", () => {
    for (const [f, texte] of Object.entries({ ...TS, ...CSS })) {
      if (f.endsWith(".test.ts") || PERMIS.has(rel(f))) continue;
      texte
        .split("\n")
        .forEach((ligne: string, i: number) => {
          // commentaires et identifiants d'icônes exclus
          const code = ligne.replace(/\/\/.*$|\/\*.*?\*\/|^\s*\*.*$/g, "");
          expect(COULEUR.exec(code)?.[0], `${rel(f)}:${i + 1} : ${ligne.trim()}`).toBeUndefined();
        });
    }
  });

  it("chaque icône a son tracé et chaque fichier SVG est déclaré", () => {
    for (const nom of ICONES) expect(trace(nom).length, nom).toBeGreaterThan(10);
    const svg = Object.keys(SVG).map((n) => n.replace(/^.*\/|\.svg$/g, ""));
    expect([...svg].sort()).toEqual([...ICONES].sort());
  });

  it("les fichiers SVG n'ont qu'un tracé, sans couleur ni script", () => {
    for (const [f, texte] of Object.entries(SVG)) {
      expect(texte.match(/<path /g)?.length, rel(f)).toBe(1);
      expect(/script|fill="#|style=/.test(texte), rel(f)).toBe(false);
    }
  });
});
