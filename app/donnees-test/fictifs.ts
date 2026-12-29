// Tableaux inventés pour les tests de l'interface, sous la forme que rend le
// Rust (`PanneauVue`) : aucun texte ni numéro ne vient d'une vraie gare, sauf la
// disposition publique des types (tables/types_panneaux.json).

import { m } from "../src/i18n";
import type { FonctionModule, ModuleVue, PaletteVue, PanneauVue, ResumePanneau } from "../src/types";
import types from "../tables/types_panneaux.json";
import valbourg from "./panneaux/valbourg-5.json";

interface TypeJson {
  lignes: number;
  ordre_prouve: boolean;
  sans_plaque: boolean;
  modules?: { fonction: string; ligne: number; x_mm: number; y_mm: number; largeur_mm: number; hauteur_mm: number; positions: number }[];
  places_vides?: { ligne: number; x_mm: number; largeur_mm: number }[];
  raison?: string;
}
const TYPES = types.types as unknown as Record<string, TypeJson>;

/** Types que l'application sait dessiner. */
export const TYPES_DESSINES = Object.keys(TYPES).filter((x) => TYPES[x]?.modules?.length && !TYPES[x]?.raison);

const vide = (position: number): PaletteVue => ({
  position, connue: false, texte: "", fond: "#2d327d", couleur_texte: "#ffffff", italique: false, oeil: false, zone_gauche: null, cartouche: null,
});

/** Un tableau de ce type, sans aucun texte connu. Clés et noms des modules comme
 *  `Panneau::generique` : numérotés seulement si la fonction se répète. */
export function vueSansTextes(type: string, sur: Partial<PanneauVue> = {}): PanneauVue {
  const x = TYPES[type];
  if (!x?.modules) throw new Error(`type inconnu : ${type}`);
  const compte: Record<string, number> = {};
  const repetee = (f: string) => (x.modules ?? []).filter((d) => d.fonction === f).length > 1;
  const modules: ModuleVue[] = x.modules.map((d) => {
    const n = (compte[d.fonction] = (compte[d.fonction] ?? 0) + 1);
    const f = d.fonction as "heure" | "autre" | "via";
    const nom = f === "autre" || f === "via" ? m(`module.${f}`, { n }) : repetee(f) ? m(`module.${f}_n`, { n }) : m(`module.${f}`);
    return { ...d, cle: n === 1 && f !== "autre" ? f : `${f}${n}`, nom, fonction: d.fonction as FonctionModule, numero: n, neutre: d.positions - 1, textes: false };
  });
  return {
    id: "montclair-1", gare: "Montclair", type, voies: ["1"], variante: null, etat: "non_controle", textes: false, bini: false,
    id_api: null, lieu: null, remarque: null, refus: null, nom: m("panneau.nom", { gare: "Montclair", voie: "1" }), voie: "1", mot_voie: null,
    ordre_prouve: x.ordre_prouve, ordre_confirme: false, cle_ordre: "montclair-1-00000000000000e5", ecritures: false, bloque: null, lignes: x.lignes, sans_plaque: x.sans_plaque,
    places_vides: x.places_vides ?? [], modules,
    palettes: Object.fromEntries(modules.map((d) => [d.cle, Array.from({ length: d.positions }, (_, i) => vide(i))])),
    obsoletes: {}, obsoletes_perso: {}, bini_palettes: [], raison_bini: m("affichage.bini_sans_textes"),
    r4_attendu: modules.map((d) => (d.positions === 40 ? "4" : "6")).join(""),
    ...sur,
  };
}

/** Valbourg, voie 5 : textes, palettes obsolètes et BINI (fichier d'import). */
export function vueValbourg(sur: Partial<PanneauVue> = {}): PanneauVue {
  const base = vueSansTextes("P5(3)");
  const modules: ModuleVue[] = valbourg.modules.map((d) => ({
    cle: d.cle, nom: m(`module.${d.cle as "via1"}`), fonction: d.fonction as FonctionModule, numero: d.numero, ligne: d.ligne, x_mm: d.x_mm, y_mm: 157 * d.ligne,
    largeur_mm: d.largeur_mm, hauteur_mm: 140, positions: d.positions, neutre: d.neutre, textes: true,
  }));
  return {
    ...base, id: valbourg.id, cle_ordre: "valbourg-5-00000000000000e5", gare: valbourg.gare, voies: valbourg.voies, voie: "5", etat: "controle_sur_document", textes: true, bini: true,
    nom: m("panneau.nom", { gare: valbourg.gare, voie: "5" }), modules,
    palettes: Object.fromEntries(valbourg.modules.map((d) => [d.cle, Array.from({ length: d.positions }, (_, i) => {
      const p = (d.palettes as Record<string, Omit<PaletteVue, "position" | "connue">>)[String(i)];
      return p ? { ...p, position: i, connue: true } : vide(i);
    })])),
    obsoletes: Object.fromEntries(valbourg.modules.map((d) => [d.cle, d.obsoletes])),
    bini_palettes: valbourg.bini, raison_bini: null, r4_attendu: valbourg.r4_attendu,
    ...sur,
  };
}

export function resume(id: string, gare: string, type: string, voies: string[] | null, sur: Partial<ResumePanneau> = {}): ResumePanneau {
  return { id, gare, type, voies, variante: null, etat: "non_controle", textes: false, bini: false, id_api: null, lieu: null, remarque: null, refus: null, ...sur };
}
