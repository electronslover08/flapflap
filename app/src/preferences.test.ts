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
