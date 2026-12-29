// @vitest-environment happy-dom
// Préférences : schéma unique, validation avant l'envoi, et reglages.json
// (partagé avec Python) jamais touché par la personnalisation, sauf `theme`.

import { describe, expect, it, vi } from "vitest";
import { DEFINITIONS, Preferences, defauts, definition, valide } from "./preferences";

const SOURCES = import.meta.glob<string>("./**/*.ts", { query: "?raw", import: "default", eager: true });

describe("schéma des préférences", () => {
  it("défauts complets, imbriqués par section, tous valides", () => {
    const d = defauts();
    expect(d.schema_version).toBe(1);
    expect((d.apparence as Record<string, unknown>).jeu_clair).toBe("windows-clair");
    for (const def of DEFINITIONS) expect(valide(def, def.defaut), def.cle).toBe(true);
  });

  it("chaque clé lue ou écrite dans le code existe dans le schéma", () => {
    const cles = new Set<string>();
    for (const [f, texte] of Object.entries(SOURCES)) {
      if (f.endsWith(".test.ts")) continue;
      for (const m of texte.matchAll(/(?:get|set|defaut)(?:<[^>]+>)?\(\s*"([a-z_]+\.[a-z_.]+)"/g)) cles.add(m[1] ?? "");
    }
    expect(cles.size).toBeGreaterThan(5);
    for (const c of cles) expect(definition(c), c).toBeDefined();
  });
});

describe("validation avant l'envoi", () => {
  it("types : booléen, choix, accent, jeu, jeux", () => {
    const d = (c: string) => definition(c) ?? DEFINITIONS[0]!;
    expect(valide(d("apparence.animations"), "oui")).toBe(false);
    expect(valide(d("apparence.taille_texte"), 125)).toBe(true);
    expect(valide(d("apparence.taille_texte"), 130)).toBe(false);
    expect(valide(d("apparence.accent"), "#ABCDEF")).toBe(true);
    expect(valide(d("apparence.accent"), "rouge")).toBe(false);
    expect(valide(d("apparence.jeu_clair"), "Mon Jeu")).toBe(false);
    expect(valide(d("apparence.jeux_perso"), [{ id: "x" }])).toBe(false);
  });

  it("durée de l'affichage et veille : sans limite et bleu par défaut, mêmes refus que le Rust", () => {
    expect(defauts().affichage).toEqual({ duree_min: 0, veille: "bleu" });
    const accepte = (cle: string, v: unknown): boolean => {
      const d = definition(cle);
      return d !== undefined && valide(d, v);
    };
    for (const v of [0, 1, 1440]) expect(accepte("affichage.duree_min", v), String(v)).toBe(true);
    for (const v of [-1, 1441, 7.5, "60", true, null, NaN]) expect(accepte("affichage.duree_min", v), String(v)).toBe(false);
    expect(accepte("affichage.veille", "bini")).toBe(true);
    for (const v of ["BINI", "rouge", 1, null]) expect(accepte("affichage.veille", v), String(v)).toBe(false);
  });

  it("mot des plaques de voie : par gare, dans la liste fermée ; mêmes refus que le Rust", () => {
    const d = definition("panneau.mots_voie") ?? DEFINITIONS[0]!;
    for (const v of [{}, { "Biel/Bienne": "Gleis/Voie", Valbourg: "" }]) expect(valide(d, v), JSON.stringify(v)).toBe(true);
    for (const v of [["Voie"], { Valbourg: "Quai" }, { Valbourg: null }, { " ": "Voie" }, { ["V".repeat(61)]: "Voie" }, null]) expect(valide(d, v), JSON.stringify(v)).toBe(false);
  });

  it("une valeur invalide est refusée et rien n'est enregistré", async () => {
    vi.useFakeTimers();
    const envoi = vi.fn(() => Promise.resolve());
    const p = new Preferences({ apparence: { taille_texte: 300, densite: "compacte" } }, envoi);
    expect(p.get("apparence.taille_texte")).toBe(100);
    expect(p.get("apparence.densite")).toBe("compacte");
    expect(p.set("apparence.taille_texte", 999)).toBe(false);
    vi.advanceTimersByTime(1000);
    expect(envoi).not.toHaveBeenCalled();
    expect(p.set("apparence.taille_texte", 110)).toBe(true);
    expect(p.modifie("apparence.taille_texte")).toBe(true);
    vi.advanceTimersByTime(600);
    expect(envoi).toHaveBeenCalledTimes(1);
    p.reinitialiser(["apparence.taille_texte"]);
    expect(p.modifie("apparence.taille_texte")).toBe(false);
    vi.useRealTimers();
  });
});

describe("tableau choisi et dispositions acceptées", () => {
  const choix = { id: "valbourg-1", gare: "Valbourg", voie: "1", type: "P5(3)", textes: true };
  const cle = (id: string): string => `${id}-0123456789abcdef`;
  /** Ce que le Rust reçoit : du JSON, où une valeur `undefined` n'existe pas. */
  const envoyer = async (p: Preferences, envoi: ReturnType<typeof vi.fn>): Promise<Record<string, Record<string, unknown>>> => {
    await p.maintenant();
    return JSON.parse(JSON.stringify(envoi.mock.lastCall?.[0])) as Record<string, Record<string, unknown>>;
  };

  it("aller-retour : choisi, envoyé, relu au démarrage suivant, encore valable", async () => {
    const accords = [cle("v".repeat(60)), cle("valbourg-1")];
    for (const c of [choix, { ...choix, textes: false }]) {
      const envoi = vi.fn(() => Promise.resolve());
      const p = new Preferences({}, envoi);
      expect(p.set("panneau.choisi", c)).toBe(true);
      expect(p.set("panneau.ordres_confirmes", accords)).toBe(true);
      const recu = await envoyer(p, envoi);
      const suivant = new Preferences(recu, envoi);
      expect(suivant.get("panneau.choisi")).toEqual(c);
      expect(suivant.get("panneau.ordres_confirmes")).toEqual(accords);
      expect(await envoyer(suivant, envoi)).toEqual(recu);
    }
  });

  it("mêmes refus que le Rust", () => {
    const d = (c: string) => definition(c) ?? DEFINITIONS[0]!;
    for (const x of [{ textes: 1 }, { textes: null }, { id: "com1" }, { id: "nul" }, { id: "v".repeat(61) }]) expect(valide(d("panneau.choisi"), { ...choix, ...x }), JSON.stringify(x)).toBe(false);
    expect(valide(d("panneau.choisi"), { ...choix, textes: undefined })).toBe(true); // préférences sans ce champ
    for (const x of ["com10", "console"]) expect(valide(d("panneau.choisi"), { ...choix, id: x }), x).toBe(true);
    for (const x of ["valbourg-1", "valbourg-1-0123456789ABCDEF", "valbourg-1-0123456789abcde", "-0123456789abcdef", cle("../x"), cle("com1"), cle("v".repeat(61))]) expect(valide(d("panneau.ordres_confirmes"), [x]), x).toBe(false);
    expect(valide(d("panneau.ordres_confirmes"), [cle("a"), cle("a")])).toBe(false);
  });

  it("une valeur reçue mais refusée ici n'est jamais remplacée par Sierre dans l'envoi", async () => {
    const envoi = vi.fn(() => Promise.resolve());
    const p = new Preferences({ panneau: { choisi: { ...choix, id: "Futur Tableau" } }, apparence: { densite: "compacte" } }, envoi);
    const recu = await envoyer(p, envoi);
    expect(recu.panneau).not.toHaveProperty("choisi");
    expect(recu.panneau).toHaveProperty("choisi_simulateur");
    expect(recu.apparence?.densite).toBe("compacte");
    // Sierre choisi pour de vrai, même égal au défaut : envoyé
    const sierre = p.defaut("panneau.choisi");
    expect(p.set("panneau.choisi", sierre)).toBe(true);
    expect((await envoyer(p, envoi)).panneau?.choisi).toEqual(sierre);
  });
});

describe("reglages.json reste au schéma 1 de Python", () => {
  it("reglagesActuels() n'écrit que les 9 clés de Python (dont theme)", () => {
    const main = SOURCES["./main.ts"] ?? "";
    const bloc = /reglagesActuels\(\): Reglages \{[\s\S]*?return \{([\s\S]*?)\};/.exec(main)?.[1] ?? "";
    const cles = [...bloc.matchAll(/^\s*([a-z_]+)[,:]/gm)].map((m) => m[1]);
    expect(cles).toEqual(["version", "port", "liaison", "adresse", "delai_verif", "maintenir", "theme", "journal_ouvert", "composition"]);
  });

  it("la personnalisation passe par les préférences, jamais par reglages.json", () => {
    for (const [f, texte] of Object.entries(SOURCES)) {
      if (f === "./main.ts" || f === "./api.ts" || f.endsWith(".test.ts")) continue;
      expect(/enregistrerReglages/.test(texte), f).toBe(false);
    }
  });
});
