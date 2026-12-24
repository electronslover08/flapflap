// Messages réels du cœur Rust (app/donnees-test/messages_rendus.json, produit
// par crates/flapflap-core/tests/messages_rendus.rs) : l'interface les rend
// exactement comme le Rust (Display, français de référence). Seule différence
// admise : les espaces insécables de la typographie française.

import { describe, expect, it } from "vitest";
import rendus from "../donnees-test/messages_rendus.json";
import { definirLangue, traduireMessage, type MessageCle } from "./i18n";

const normal = (s: string) => s.replace(/[  ]/g, " ");

describe("messages du Rust rendus par l'interface", () => {
  it("même texte que le Display du Rust, en français", () => {
    definirLangue("fr");
    const cas = rendus as { message: MessageCle; rendu: string }[];
    expect(cas.length).toBeGreaterThan(150);
    const ecarts = cas.filter((c) => normal(traduireMessage(c.message)) !== c.rendu).map((c) => `${c.message.cle} : « ${normal(traduireMessage(c.message))} » ≠ « ${c.rendu} »`);
    expect(ecarts).toEqual([]);
  });

  it("paramètres insérés tels quels (trames, chemins : pas de typographie)", () => {
    definirLangue("fr");
    const m = { cle: "service.envoye", params: { trame: "<SOH> : x ; y" } };
    expect(traduireMessage(m)).toBe("Envoyé : <SOH> : x ; y");
  });
});
