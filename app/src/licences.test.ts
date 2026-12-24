// Licences tierces (lot 6) : fichiers générés par outils/generer_licences.py
// à jour des dépendances (empreintes de Cargo.lock, package-lock.json,
// about.toml), contenu attendu, et paquet JavaScript limité aux
// `dependencies` déclarées (rien d'autre n'entre dans le paquet Vite).

import { describe, expect, it } from "vitest";
import pkg from "../package.json";
import empreintes from "../licences/empreintes.json";

const sources = import.meta.glob<string>(["../Cargo.lock", "../package-lock.json", "../about.toml"], { query: "?raw", import: "default", eager: true });
const licences = import.meta.glob<string>("../licences/*.txt", { query: "?raw", import: "default", eager: true });
const code = import.meta.glob<string>(["./**/*.ts", "!./**/*.test.ts"], { query: "?raw", import: "default", eager: true });

async function sha256(texte: string): Promise<string> {
  const h = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(texte));
  return [...new Uint8Array(h)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

describe("licences tierces", () => {
  it("à jour : empreintes des fichiers de dépendances (sinon : py outils/generer_licences.py)", async () => {
    for (const [nom, attendu] of Object.entries(empreintes)) {
      const texte = sources[`../${nom}`];
      expect(texte, nom).toBeTypeOf("string");
      expect(await sha256(texte ?? ""), nom).toBe(attendu);
    }
  });

  it("contenu : composants principaux et éléments ajoutés à la main", () => {
    const rust = licences["../licences/rust.txt"] ?? "";
    for (const c of ["serialport ", "tauri ", "serde ", "Mozilla Public License 2.0"]) expect(rust, c).toContain(c);
    // MPL-2.0, section 3.2 : où obtenir le code source de ces composants
    expect(rust).toContain("https://crates.io/crates/serialport/");
    expect(licences["../licences/javascript.txt"]).toContain("@tauri-apps/api");
    const autres = licences["../licences/autres.txt"] ?? "";
    expect(autres).toContain("Fluent UI System Icons");
    expect(autres).toContain("Copyright (c) 2023 Dracula Theme");
  });

  it("aucune référence aux documents confidentiels du fabricant", () => {
    const interdits = [/0100\.054/, /annax/i, /passenger\s+electronics/i, /palinc_dico/i, /SER\s+2017/, /\b5494\b/];
    for (const [f, texte] of Object.entries(licences)) for (const motif of interdits) expect(motif.test(texte), `${f} : ${motif}`).toBe(false);
  });

  it("le code de l'interface n'importe que des dépendances déclarées", () => {
    const declarees = Object.keys(pkg.dependencies);
    for (const [f, texte] of Object.entries(code)) {
      for (const m of texte.matchAll(/^\s*import\s[^"']*["']([^"'.][^"']*)["']/gm)) {
        const spec = m[1] ?? "";
        expect(declarees.some((d) => spec === d || spec.startsWith(`${d}/`)), `${f} : ${spec}`).toBe(true);
      }
    }
  });
});
