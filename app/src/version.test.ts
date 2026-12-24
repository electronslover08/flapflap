// Version de l'application : une seule source, app/Cargo.toml
// ([workspace.package]) ; Tauri la reprend (pas de « version » dans
// tauri.conf.json : tauri-codegen prend alors CARGO_PKG_VERSION) ; package.json
// doit dire la même chose.

import { describe, expect, it } from "vitest";

const fichiers = import.meta.glob<string>(["../Cargo.toml", "../package.json", "../src-tauri/tauri.conf.json"], {
  query: "?raw",
  import: "default",
  eager: true,
});

describe("version", () => {
  it("une seule source : Cargo.toml, égale à package.json, absente de tauri.conf.json", () => {
    const cargo = /\[workspace\.package\][^[]*?\bversion\s*=\s*"([^"]+)"/s.exec(fichiers["../Cargo.toml"] ?? "")?.[1];
    const pkg = (JSON.parse(fichiers["../package.json"] ?? "{}") as { version?: string }).version;
    const tauri = JSON.parse(fichiers["../src-tauri/tauri.conf.json"] ?? "{}") as { version?: string };
    expect(cargo).toMatch(/^\d+\.\d+\.\d+$/);
    expect(pkg).toBe(cargo);
    expect(tauri.version).toBeUndefined();
  });
});
