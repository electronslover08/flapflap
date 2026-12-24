// @vitest-environment happy-dom
// Fonctions pures de l'interface : textes (paramètres, pluriels, typographie
// française), barre d'état, couleurs du journal, écarts de la relecture R2.

import { describe, expect, it } from "vitest";
import { classeLigne } from "./composants/journal";
import { existe, t, texte, typographie } from "./i18n";
import { CHAMPS, neutre, positionMinute } from "./tables";
import { actionStatut, pourStatut, resumeAlerte, suiviDeconnexion } from "./statut";
import { decrire, ecarts } from "./vues/affichage";

describe("textes", () => {
  it("paramètres remplacés, clé inconnue rendue telle quelle", () => {
    expect(t("ports.absent", { port: "COM7" })).toBe("COM7 (absent)");
    expect(texte("cle.inconnue")).toBe("cle.inconnue");
    expect(t("liaison.connecte")).toBe("Connecté · {port}");
  });

  it("pluriels par Intl.PluralRules (français : 1 → one, 2 → other)", () => {
    expect(t("relu.ecarts", { n: 1, liste: "x" })).toBe("Relu : 1 écart — x");
    expect(t("relu.ecarts", { n: 2, liste: "x" })).toBe("Relu : 2 écarts — x");
  });

  it("typographie française : insécables avant : ; ! ? et dans « »", () => {
    expect(typographie("Port : « COM3 » ; prêt ?", "fr")).toBe("Port : « COM3 » ; prêt ?");
    expect(typographie("Port : x", "en")).toBe("Port : x");
    // nombre et unité inséparables, toutes langues ; pas avant un mot (« 3 sur »)
    expect(typographie("~12 s et 30 V", "en")).toBe("~12 s et 30 V");
    expect(typographie("3 sur 5", "fr")).toBe("3 sur 5");
  });
});

describe("barre d'état et journal", () => {
  it("les lignes de détail (indentées) restent au journal (V10)", () => {
    expect(pourStatut("Envoyé : <SOH>…", "ok")).toBe(true);
    expect(pourStatut("    Face 1 : « 00000000 »", "info")).toBe(false);
    expect(pourStatut("-> trame", "octets")).toBe(false);
  });

  it("résumé d'une alerte : avant le premier « : », 90 caractères au plus", () => {
    expect(resumeAlerte("LC : tableau en mode TEST")).toBe("LC");
    expect(resumeAlerte("Le contrôleur est en mode TEST (interrupteur de la carte vers le HAUT) : il ignore")).toBe("Le contrôleur est en mode TEST");
    expect(resumeAlerte("Die Steuerung ist im TEST-Modus (Schalter der Karte nach OBEN): Sie")).toBe("Die Steuerung ist im TEST-Modus");
    expect(resumeAlerte("x".repeat(200)).length).toBe(90);
  });

  it("Déconnecter n'est pas une liaison perdue (état « occupé » intermédiaire)", () => {
    const occupe = { connecte: true, occupe: true };
    const libreConnecte = { connecte: true, occupe: false };
    const deconnecte = { connecte: false, occupe: false };
    // clic sur Déconnecter : demandée, puis occupé (encore connecté), puis déconnecté
    let s = suiviDeconnexion(true, occupe, true, false);
    expect(s).toEqual({ demandee: true, perdue: false });
    s = suiviDeconnexion(true, deconnecte, s.demandee, s.perdue);
    expect(s).toEqual({ demandee: false, perdue: false });
    // perte réelle (rien demandé) : perdue, jusqu'à la prochaine connexion
    s = suiviDeconnexion(true, deconnecte, false, false);
    expect(s.perdue).toBe(true);
    expect(suiviDeconnexion(false, deconnecte, false, true).perdue).toBe(true);
    expect(suiviDeconnexion(false, libreConnecte, false, true).perdue).toBe(false);
    // Déconnecter échoue (encore connecté une fois libre) : drapeau oublié,
    // une perte ultérieure est bien signalée
    s = suiviDeconnexion(true, libreConnecte, true, false);
    expect(s.demandee).toBe(false);
    expect(suiviDeconnexion(true, deconnecte, s.demandee, s.perdue).perdue).toBe(true);
  });

  it("messages avec action : par la clé, alerte du tableau comprise", () => {
    expect(actionStatut({ cle: "ports.aucun_detecte" })).toBe("actualiser_ports");
    expect(actionStatut({ cle: "ports.absent_journal", params: { port: "COM3" } })).toBe("actualiser_ports");
    expect(actionStatut({ cle: "service.pas_de_reponse", params: { adresse: "020" } })).toBe("connexion");
    expect(actionStatut({ cle: "service.liaison_perdue" })).toBe("reconnecter");
    expect(actionStatut({ cle: "cotapi.alerte.test" })).toBe("aide");
    expect(actionStatut({ cle: "service.alerte", params: { alerte: { cle: "cotapi.alerte.test" } } })).toBe("aide");
    expect(actionStatut({ cle: "service.alerte", params: { alerte: { cle: "cotapi.alerte.parite" } } })).toBe("connexion");
    expect(actionStatut({ cle: "service.port_ouvert" })).toBeNull();
    expect(actionStatut("texte libre")).toBeNull();
    expect(actionStatut(undefined)).toBeNull();
  });

  it("chaque clé d'action existe au dictionnaire, avec son libellé", () => {
    for (const cle of ["ports.aucun_detecte", "ports.absent_journal", "service.choisir_port", "service.ouverture_impossible", "service.pas_de_reponse", "service.liaison_perdue", "cotapi.alerte.test", "cotapi.alerte.transmission", "cotapi.alerte.parite", "cotapi.alerte.trame"]) {
      const a = actionStatut({ cle });
      expect(a, cle).not.toBeNull();
      expect(existe(cle), cle).toBe(true);
      expect(existe(`action.${a}`), `action.${a}`).toBe(true);
    }
  });

  it("octets : envoi et réception dans leur couleur", () => {
    expect(classeLigne("octets", "  -> <SOH>")).toBe("envoi");
    expect(classeLigne("octets", "  <- (rien)")).toBe("reception");
    expect(classeLigne("info", "x")).toBeUndefined();
    expect(classeLigne("erreur", "x")).toBe("erreur");
  });
});

describe("relecture R2", () => {
  const envoi = CHAMPS.map((c) => neutre(c.cle));
  envoi[0] = 14;
  envoi[1] = positionMinute(32);
  envoi[7] = 26;

  it("identique : aucun écart", () => {
    expect(ecarts(envoi, envoi)).toEqual([]);
  });

  it("un écart par module différent, texte des palettes", () => {
    const relu: (number | null)[] = [...envoi];
    relu[7] = 12;
    relu[2] = null;
    expect(ecarts(envoi, relu)).toEqual([
      "Retard : « code inconnu » au lieu de « (neutre) »",
      "Destination : « Genève Aéroport » au lieu de « Lausanne »",
    ]);
  });

  it("description pour le Narrateur : un module après l'autre", () => {
    const d = decrire(envoi);
    expect(d.startsWith("Heure : ")).toBe(true);
    expect(d).toContain("Destination : Lausanne");
    expect(decrire(null)).toBe("inconnu");
  });
});
