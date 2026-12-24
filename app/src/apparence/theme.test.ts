// @vitest-environment happy-dom
// Moteur de thèmes : jeux complets, contrastes, accent dérivé, options,
// et invariance des palettes du tableau sous plusieurs jeux (contrainte 3).

import { describe, expect, it } from "vitest";
import { contraste } from "./couleur";
import { CONTRASTES, JEUX_FOURNIS, NOMS_JETONS, appliquer, calculer, deriverAccent, echecsContraste, jeuFourni, validerJeu, type Apparence, type Jeu } from "./theme";
import { planPalette, planTableau } from "../palettes/rendu";
import type { Mesureur } from "../palettes/ajuster";
import { CHAMPS } from "../tables";

const RENDU = import.meta.glob<string>("../palettes/rendu.ts", { query: "?raw", import: "default", eager: true });

const BASE: Apparence = {
  jeu_clair: "windows-clair",
  jeu_sombre: "windows-sombre",
  accent: "jeu",
  accent_barre_titre: false,
  densite: "normale",
  taille_texte: 100,
  animations: true,
  contraste_bordures: false,
  jeux_perso: [],
};

const jeu = (id: string): Jeu => {
  const j = jeuFourni(id);
  if (!j) throw new Error(id);
  return j;
};

describe("jeux fournis", () => {
  it("Windows clair, Windows sombre, Contraste élevé, Dracula", () => {
    expect(JEUX_FOURNIS.map((j) => j.id)).toEqual(["windows-clair", "windows-sombre", "contraste-eleve", "dracula"]);
    expect(NOMS_JETONS).toHaveLength(46);
  });

  it("chaque jeu définit TOUS les jetons, et seulement eux, et passe la validation", () => {
    for (const j of JEUX_FOURNIS) {
      expect(Object.keys(j.couleurs).sort(), j.id).toEqual([...NOMS_JETONS].sort());
      expect(validerJeu(j), j.id).toEqual([]);
    }
  });

  it("chaque jeu respecte les 47 paires de contraste (4,5:1 texte, 3:1 bordures et contrôles)", () => {
    expect(CONTRASTES).toHaveLength(47);
    for (const j of JEUX_FOURNIS) expect(echecsContraste(j.couleurs), j.id).toEqual([]);
  });

  it("Dracula garde les couleurs de la spécification là où elles passent", () => {
    const c = jeu("dracula").couleurs;
    expect([c.fond, c.texte, c.accent, c.erreur, c.succes, c["journal-envoi"]]).toEqual(["#282a36", "#f8f8f2", "#bd93f9", "#ff5555", "#50fa7b", "#8be9fd"]);
  });
});

describe("accent dérivé (OKLCH)", () => {
  const clair = jeu("windows-clair").couleurs;
  const sombre = jeu("windows-sombre").couleurs;

  it("clair : texte blanc, accent à ≥ 5:1, survol et appui à ≥ 4,5:1, accent en texte lisible partout", () => {
    for (const base of ["#0078d4", "#ffb900", "#107c10", "#e3008c", "#69797e"]) {
      const d = deriverAccent(base, "clair", clair);
      expect(d["sur-accent"]).toBe("#ffffff");
      expect(contraste(d.accent ?? "", "#ffffff"), base).toBeGreaterThanOrEqual(5);
      expect(contraste(d["accent-survol"] ?? "", "#ffffff"), base).toBeGreaterThanOrEqual(4.5);
      expect(contraste(d["accent-appui"] ?? "", "#ffffff"), base).toBeGreaterThanOrEqual(4.5);
      for (const f of ["surface", "fond", "fond-barre", "calque"]) expect(contraste(d["accent-texte"] ?? "", clair[f] ?? ""), `${base} sur ${f}`).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("sombre : texte noir, accent pâle à ≥ 8:1 avec le noir (comme les thèmes sombres Windows)", () => {
    for (const base of ["#0078d4", "#8764b8", "#d13438"]) {
      const d = deriverAccent(base, "sombre", sombre);
      expect(d["sur-accent"]).toBe("#000000");
      expect(contraste(d.accent ?? "", "#000000"), base).toBeGreaterThanOrEqual(8);
      expect(echecsContraste({ ...sombre, ...d }), base).toEqual([]);
    }
  });

  it("une base déjà conforme n'est pas changée", () => {
    expect(deriverAccent("#005fb8", "clair", clair).accent).toBe("#005fb8");
  });
});

describe("calcul des couleurs", () => {
  it("accent « jeu » : les couleurs du jeu, inchangées", () => {
    expect(calculer(BASE, "clair", null).couleurs).toEqual(jeu("windows-clair").couleurs);
    expect(calculer(BASE, "sombre", null).jeu.id).toBe("windows-sombre");
  });

  it("accent de Windows : variante claire en clair, sombre en sombre ; absent : celle du jeu", () => {
    const sys = { accent: "#9a0089", clair: "#8c007c", sombre: "#ff35ee" };
    expect(calculer({ ...BASE, accent: "systeme" }, "clair", sys).couleurs.accent).toBe("#8c007c");
    expect(calculer({ ...BASE, accent: "systeme" }, "sombre", sys).couleurs["sur-accent"]).toBe("#000000");
    expect(calculer({ ...BASE, accent: "systeme" }, "clair", null).couleurs.accent).toBe("#005fb8");
  });

  it("bordures renforcées : toutes les bordures prennent la bordure de contrôle (≥ 3:1)", () => {
    const c = calculer({ ...BASE, contraste_bordures: true }, "clair", null).couleurs;
    expect(c.bordure).toBe(c["bordure-controle"]);
    expect(c.separateur).toBe(c["bordure-controle"]);
  });

  it("barre de titre : système pour les jeux Windows, du jeu pour Dracula, de l'accent si demandé, jamais sous contraste Windows", () => {
    expect(calculer(BASE, "clair", null).barre).toBeNull();
    expect(calculer({ ...BASE, jeu_sombre: "dracula" }, "sombre", null).barre).toEqual({ fond: "#21222c", texte: "#f8f8f2", bordure: "#44475a" });
    const a = calculer({ ...BASE, accent: "#0078d4", accent_barre_titre: true }, "clair", null);
    expect(a.barre?.fond).toBe(a.couleurs.accent);
    expect(calculer({ ...BASE, accent_barre_titre: true }, "clair", null, true).barre).toBeNull();
  });

  it("jeu personnalisé choisi ; jeu inconnu : repli sur Windows", () => {
    const perso: Jeu = { ...jeu("dracula"), id: "mon-jeu", nom: "Mon jeu", couleurs: { ...jeu("dracula").couleurs, fond: "#101010" } };
    expect(calculer({ ...BASE, jeu_sombre: "mon-jeu", jeux_perso: [perso] }, "sombre", null).couleurs.fond).toBe("#101010");
    expect(calculer({ ...BASE, jeu_clair: "inconnu" }, "clair", null).jeu.id).toBe("windows-clair");
  });

  it("contraste insuffisant : rapport mesuré et correction proposée", () => {
    const c: Record<string, string> = { ...jeu("dracula").couleurs, "texte-2": "#6272a4" };
    const e = echecsContraste(c).filter((x) => x.avant === "texte-2");
    expect(e.map((x) => x.fond)).toEqual(["fond", "fond-barre", "surface", "calque"]);
    expect(e[0]?.mesure).toBe(3.02);
    expect(contraste(e[0]?.correction ?? "", c.fond ?? "")).toBeGreaterThanOrEqual(4.5);
  });
});

describe("validation d'un jeu (avant l'envoi au Rust)", () => {
  it("refus motivé", () => {
    const j = { ...jeu("dracula"), id: "Pas Bon", version: 2, couleurs: { ...jeu("dracula").couleurs, fond: "bleu", inconnu: "#000000" } } as unknown;
    expect(validerJeu(j)).toEqual(["theme.erreur.version_future", "theme.erreur.id", "theme.erreur.couleur", "theme.erreur.jeton_inconnu"]);
    expect(validerJeu([1])).toEqual(["theme.erreur.objet"]);
  });
});

describe("application", () => {
  it("variables CSS, échelle, densité, animations", () => {
    appliquer(calculer({ ...BASE, taille_texte: 125, densite: "compacte", animations: false }, "sombre", null), { ...BASE, taille_texte: 125, densite: "compacte", animations: false });
    const r = document.documentElement;
    expect(r.style.getPropertyValue("--c-fond")).toBe("#202020");
    expect(r.style.getPropertyValue("--echelle")).toBe("1.25");
    expect(r.style.getPropertyValue("--compact")).toBe("1");
    expect(r.hasAttribute("data-sans-animation")).toBe(true);
  });
});

describe("palettes : même rendu sous tous les jeux (contrainte 3)", () => {
  const mesure: Mesureur = { largeur: (t, p) => t.length * 0.6 * Number(/(\d+)px/.exec(p)?.[1] ?? 0), interligne: (p) => 1.15 * Number(/(\d+)px/.exec(p)?.[1] ?? 0) };
  const positions = CHAMPS.map((c, i) => (i === 7 ? 26 : i === 3 ? 4 : c.positions - 1));
  const plans = () => JSON.stringify([planTableau(mesure, 900, 260, positions), ...CHAMPS.map((c) => planPalette(mesure, 0, 0, 158, 30, c.cle, 1))]);

  it("Windows clair, Windows sombre, Contraste élevé, Dracula, jeu personnalisé : plans identiques", () => {
    const resultats = new Set<string>();
    const perso: Jeu = { ...jeu("windows-clair"), id: "rose", nom: "Rose", couleurs: { ...jeu("windows-clair").couleurs, fond: "#ffc0cb" } };
    for (const [j, mode] of [["windows-clair", "clair"], ["windows-sombre", "sombre"], ["contraste-eleve", "sombre"], ["dracula", "sombre"], ["rose", "clair"]] as const) {
      const a = { ...BASE, jeu_clair: j, jeu_sombre: j, accent: "#e3008c", taille_texte: 125, jeux_perso: [perso] };
      appliquer(calculer(a, mode, null), a);
      resultats.add(plans());
    }
    expect(resultats.size).toBe(1);
  });

  it("le rendu ne lit aucune variable CSS ni style calculé", () => {
    const source = Object.values(RENDU)[0] ?? "";
    expect(source.length).toBeGreaterThan(1000);
    expect(/getComputedStyle|getPropertyValue|var\(--|echelle|preferences|i18n/.test(source)).toBe(false);
  });
});
