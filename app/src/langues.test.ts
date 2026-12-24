// @vitest-environment happy-dom
// Langues (lot 3) : dictionnaires complets et cohérents avec le français de
// référence, langue du système, pseudo-localisation, changement de langue à
// chaud (journal compris), typographie propre à chaque langue.

import { afterEach, describe, expect, it } from "vitest";
import { Journal } from "./composants/journal";
import {
  LANGUES,
  PSEUDO,
  definirLangue,
  langue,
  locale,
  m,
  nomLangue,
  pseudoLocaliser,
  rendre,
  resoudreLangue,
  t,
  traduireMessage,
  type Dictionnaire,
} from "./i18n";
import { premierePhrase, resumeAlerte } from "./statut";

const fichiers = import.meta.glob<Dictionnaire>("../i18n/*.json", { eager: true, import: "default" });
const dicos: Record<string, Dictionnaire> = {};
for (const [chemin, d] of Object.entries(fichiers)) dicos[chemin.replace(/^.*\/|\.json$/g, "")] = d;
const fr = dicos.fr as Dictionnaire;

const formes = (v: Dictionnaire[string]): string[] => (typeof v === "string" ? [v] : Object.values(v).filter((f): f is string => typeof f === "string"));
const params = (v: Dictionnaire[string]) => [...new Set(formes(v).flatMap((f) => f.match(/\{\w+(?::<\d+)?\}/g) ?? []))].sort();
const tete = (s: string) => /^\s*/.exec(s)?.[0] ?? "";
const suspension = (s: string) => /(\.\.\.|…)$/.test(s);

afterEach(() => definirLangue("fr"));

describe("dictionnaires", () => {
  it("les quatre langues sont là, et seulement elles", () => {
    expect(Object.keys(dicos).sort()).toEqual([...LANGUES].sort());
  });

  for (const l of LANGUES) {
    it(`${l} : mêmes clés, paramètres et invariants que le français`, () => {
      const d = dicos[l] as Dictionnaire;
      expect(Object.keys(d).sort()).toEqual(Object.keys(fr).sort());
      const categories = new Intl.PluralRules(l).resolvedOptions().pluralCategories.slice().sort();
      const ecarts: string[] = [];
      for (const [k, v] of Object.entries(d)) {
        const r = fr[k] as Dictionnaire[string];
        if (typeof v !== typeof r) ecarts.push(`${k} : pluriel ou non`);
        if (typeof v === "object" && JSON.stringify(Object.keys(v).sort()) !== JSON.stringify(categories)) ecarts.push(`${k} : catégories ${Object.keys(v)}`);
        if (JSON.stringify(params(v)) !== JSON.stringify(params(r))) ecarts.push(`${k} : paramètres ${params(v)} / ${params(r)}`);
        const r0 = formes(r)[0] ?? "";
        for (const f of formes(v)) {
          if (!k.startsWith("liste.") && tete(f) !== tete(r0)) ecarts.push(`${k} : espaces de tête`);
          for (const fl of ["->", "<-"]) if (f.trimStart().startsWith(fl) !== r0.trimStart().startsWith(fl)) ecarts.push(`${k} : flèche ${fl}`);
          if (suspension(f) !== suspension(r0)) ecarts.push(`${k} : points de suspension`);
        }
      }
      expect(ecarts).toEqual([]);
    });
  }

  it("chaque langue se nomme elle-même", () => {
    expect(LANGUES.map(nomLangue)).toEqual(["Français", "Deutsch", "Italiano", "English"]);
  });
});

describe("langue du système", () => {
  it("première langue préférée prise en charge, sinon l'anglais (comme le Rust)", () => {
    expect(resoudreLangue("systeme", ["de-CH", "fr-CH"])).toBe("de");
    expect(resoudreLangue("systeme", ["es-ES", "it-IT"])).toBe("it");
    expect(resoudreLangue("systeme", ["es-ES"])).toBe("en");
    expect(resoudreLangue("systeme", [])).toBe("en");
    expect(resoudreLangue("it", ["fr-FR"])).toBe("it");
    expect(resoudreLangue(PSEUDO, ["fr-FR"])).toBe(PSEUDO);
  });
});

describe("changement de langue", () => {
  it("textes de l'interface et messages du Rust dans la nouvelle langue", () => {
    definirLangue("de");
    expect(langue()).toBe("de");
    expect(document.documentElement.lang).toBe("de");
    expect(t("vue.affichage")).toBe("Anzeige");
    expect(traduireMessage({ cle: "service.port_ouvert", params: { port: "COM3", bauds: "9600", format: "7E1", cible: { cle: "cible.tableau" } } })).toBe(
      "Port COM3 geöffnet (9600 Baud, 7E1) - Ziel: Anzeiger (Steuerung COTAP-I).",
    );
    definirLangue("it");
    expect(traduireMessage({ cle: "relu.ecarts", params: { n: 1000000, liste: "x" } })).toBe("Riletto: 1000000 differenze — x");
    definirLangue("en");
    expect(t("relu.ecarts", { n: 1, liste: "x" })).toBe("Read back: 1 difference — x");
  });

  it("typographie : espaces insécables du français seulement", () => {
    definirLangue("fr");
    expect(t("etat.alerte", { texte: "x" })).toBe("Alerte : x");
    definirLangue("de");
    expect(t("etat.alerte", { texte: "x" })).toBe("Warnung: x");
    // nombre + unité insécables dans toutes les langues, paramètre compris
    expect(traduireMessage({ cle: "service.verification", params: { delai: "13" } })).toBe("Prüfung in 13 s (Drehung der Fallblätter)...");
  });

  it("le journal se réécrit dans la nouvelle langue", () => {
    const j = new Journal(() => undefined);
    j.ajouter("10:00:00", { cle: "service.deconnecte" }, "info");
    j.ajouter("10:00:01", "COM3 : texte du système", "erreur");
    expect(j.contenu()).toContain("Déconnecté.");
    definirLangue("en");
    j.traduire();
    expect(j.contenu()).toContain("10:00:00  Disconnected.");
    expect(j.contenu()).toContain("COM3 : texte du système"); // texte final : jamais traduit
  });

  it("résumé d'alerte au premier deux-points ou à la première parenthèse, quelle que soit la typographie", () => {
    // lot 5 : « (voir S1) » reste en infobulle et au journal (barre d'état
    // partagée avec le bouton d'action)
    definirLangue("fr");
    const a = traduireMessage({ cle: "cotapi.alerte.transmission" });
    expect(resumeAlerte(a)).toBe("Erreur de transmission");
    definirLangue("en");
    expect(resumeAlerte(traduireMessage({ cle: "cotapi.alerte.transmission" }))).toBe("Transmission error");
    expect(rendre(m("etat.termine"))).toBe("Done.");
  });

  it("barre d'état : première phrase seulement (K4), abréviations et références gardées", () => {
    definirLangue("fr");
    const pas = traduireMessage({ cle: "service.pas_de_reponse", params: { adresse: "020" } });
    expect(premierePhrase(pas)).toBe("Pas de réponse de l'adresse 020.");
    const brk = traduireMessage({ cle: "service.break_envoye" });
    expect(premierePhrase(brk)).toBe("BREAK envoyé : le contrôleur se réinitialise (doc. 0100.054.03 §2.6).");
    expect(premierePhrase("Lecture de l'état du tableau 020...")).toBe("Lecture de l'état du tableau 020...");
    definirLangue("de");
    expect(premierePhrase(traduireMessage({ cle: "assistant.retour_zero", params: { adresse: "007" } }))).toBe("Modul 007: zurück auf Position 0.");
  });
});

describe("pseudo-localisation", () => {
  const p = pseudoLocaliser(fr);

  it("allonge d'environ 35 %, garde gabarits, têtes, flèches et suspension", () => {
    const ecarts: string[] = [];
    for (const [k, v] of Object.entries(p)) {
      const r = fr[k] as Dictionnaire[string];
      if (JSON.stringify(params(v)) !== JSON.stringify(params(r))) ecarts.push(`${k} : paramètres`);
      const r0 = formes(r)[0] ?? "";
      const f = formes(v)[0] ?? "";
      if (!k.startsWith("liste.") && tete(f) !== tete(r0)) ecarts.push(`${k} : tête`);
      if (suspension(f) !== suspension(r0)) ecarts.push(`${k} : suspension`);
      for (const fl of ["->", "<-"]) if (f.trimStart().startsWith(fl) !== r0.trimStart().startsWith(fl)) ecarts.push(`${k} : flèche`);
      // allongement mesuré hors gabarits (les paramètres ne changent pas de longueur)
      const sans = (s: string) => s.replace(/\{[^}]*\}/g, "").length;
      if (sans(r0) >= 20 && /\p{L}/u.test(r0) && sans(f) < sans(r0) * 1.3) ecarts.push(`${k} : ${sans(f)} / ${sans(r0)}`);
    }
    expect(ecarts).toEqual([]);
    expect(p.brut).toBe("{texte}");
    expect(p["liste.virgule"]).toBe(", ");
    expect(p["vue.affichage"]).toBe("[Åffíçhágé···]");
  });

  it("la pseudo-langue suit les règles du français pour Intl", () => {
    definirLangue(PSEUDO);
    expect(locale()).toBe("fr");
    expect(document.documentElement.lang).toBe("fr");
    expect(t("vue.modules")).toMatch(/^\[.*\]$/);
  });
});
