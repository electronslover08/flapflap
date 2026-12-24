// @vitest-environment happy-dom
// Vue « Programmation des modules » : liaison choisie à l'étape 00 et boutons
// permis selon cette liaison (réparer, sauvegarder, restaurer, tester et
// lectures à l'unité : par le contrôleur seulement).

import { describe, expect, it, vi } from "vitest";
import { VueModules } from "./vues/modules";

function vue() {
  const cheminChange = vi.fn();
  const rien = () => undefined;
  const v = new VueModules({ cheminChange, palinc: rien, demarrer: rien, chercher: rien, ouvrirDossier: rien });
  document.body.replaceChildren(v.element);
  return { v, cheminChange };
}

describe("liaison avec les modules", () => {
  it("par le contrôleur au départ, consignes selon le choix", () => {
    const { v, cheminChange } = vue();
    expect(v.liaisonChoisie()).toBe("modules_cotapi");
    v.definirControleur(20);
    const visibles = () => [...v.pages[0].querySelectorAll<HTMLElement>("span")].filter((e) => !e.hidden).map((e) => e.textContent ?? "").join(" ");
    expect(visibles()).toContain("carte contrôleur en place");
    expect(visibles()).toContain("020");
    expect(visibles()).not.toContain("carte contrôleur retirée");
    const brancher = [...v.pages[1].querySelectorAll<HTMLElement>("span")].find((e) => e.textContent?.startsWith("1. Brancher"));
    expect(brancher?.hidden).toBe(true);
    v.definirLiaison("modules");
    expect(brancher?.hidden).toBe(false);
    expect(cheminChange).toHaveBeenCalledOnce();
    expect(v.liaisonChoisie()).toBe("modules");
    expect(visibles()).toContain("carte contrôleur retirée");
    expect(visibles()).not.toContain("carte contrôleur en place");
  });

  it("boutons permis selon la liaison ouverte", () => {
    const { v } = vue();
    const communs = [v.btLire, v.btAller, v.btChercher, v.btStep, v.btZero, v.btTourner, v.btPulse1];
    const parCotapi = [v.btReparer, v.btSauvegarder, v.btRestaurer, v.btTester, v.btTable, v.btLireBrut];
    // [communs, par le contrôleur] : tous permis, tous refusés, ou mélange
    const etat = () => [communs, parCotapi].map((l) => [...new Set(l.map((b) => !b.disabled))]);
    v.majBoutons(null, true, false);
    expect(etat()).toEqual([[false], [false]]);
    v.majBoutons("modules_cotapi", true, false);
    expect(etat()).toEqual([[true], [true]]);
    expect(v.navigation.suivant.disabled).toBe(false);
    expect(v.navigation.precedent.disabled).toBe(false);
    v.majBoutons("modules", true, false);
    expect(etat()).toEqual([[true], [false]]);
    // la liaison ne change pas pendant qu'elle est ouverte
    expect(v.chemins.modules.disabled).toBe(true);
  });

  it("le test des positions s'arrête avec son propre bouton", () => {
    const palinc = vi.fn();
    const chercher = vi.fn();
    const rien = () => undefined;
    const v = new VueModules({ cheminChange: rien, palinc, demarrer: rien, chercher, ouvrirDossier: rien });
    v.majBoutons("modules_cotapi", true, false);
    v.btTester.click();
    expect(palinc).toHaveBeenCalledExactlyOnceWith("tester");
    v.majBoutons("modules_cotapi", false, true);
    expect(v.btTester.textContent).toBe("Arrêter");
    v.btTester.click();
    expect(chercher).toHaveBeenCalledOnce();
    expect(palinc).toHaveBeenCalledOnce();
  });

  it("type affiché : l'octet écrit par le contrôleur, le type simple en direct", () => {
    const { v } = vue();
    v.definirNbPositions("62");
    expect(v.typeCode.textContent).toContain("42");
    v.grand.click();
    expect(v.typeCode.textContent).toContain("02");
    v.definirLiaison("modules");
    expect(v.typeCode.textContent).toBe("type 2");
  });

  it("cavalier de test : adresse 000 verrouillée, abandonné en direct", () => {
    const { v } = vue();
    v.definirAdresse("7");
    v.cavalier.click();
    expect(v.champs()).toMatchObject({ adresse: "0", nouvelle_adresse: "7", cavalier: true });
    expect(v.adresse.disabled).toBe(true);
    v.definirLiaison("modules");
    expect(v.champs().cavalier).toBe(false);
    expect([v.adresse.disabled, v.serie.readOnly, v.autres.hidden]).toEqual([false, true, true]);
  });

  it("réparer : seulement par le contrôleur, avec la place choisie", () => {
    const { v } = vue();
    const zone = v.btReparer.closest<HTMLElement>(".colonne");
    expect(zone?.hidden).toBe(false);
    v.definirLiaison("modules");
    expect(zone?.hidden).toBe(true);
    expect(v.champs().place).toBe("");
    v.champModule.value = "destination";
    expect(v.champs(true)).toMatchObject({ place: "destination", confirme: true });
  });
});
