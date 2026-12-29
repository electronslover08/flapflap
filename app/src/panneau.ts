// Le tableau choisi, vu par l'interface. Toute la disposition (modules, tailles,
// lignes, places vides, plaque) et toutes les palettes viennent de la
// `PanneauVue` rendue par le Rust ; aucune vue ne suppose plus huit modules.
//
// Au chargement, le tableau courant est Sierre, reconstruit depuis tables.ts
// (égal à donnees-test/panneau_sierre.json, vérifié par panneau.test.ts) : la
// vue du démarrage le remplace avant la première image.

import { m, rendre, t } from "./i18n";
import { normaliser } from "./palettes/filtre";
import { sansCrochets } from "./palettes/pictogrammes";
import { CHAMPS, POSITION_ABSENTE, positionMinute, tables, textePosition as texteSierre, type Cle, type Entree } from "./tables";
import type { FonctionModule, ModuleVue, PaletteVue, PanneauVue } from "./types";

/** Tableau intégré, seul dont la composition est dans reglages.json. */
export const ID_SIERRE = "sierre-voie-3";

/** Nom d'une palette : zone gauche, texte et cartouche (« S 3 », « TGV Lyria »).
 *  Beaucoup de lignes S n'ont qu'une zone gauche : le texte seul serait vide. */
export function nomPalette(p: Pick<PaletteVue, "zone_gauche" | "texte" | "cartouche">): string {
  return [p.zone_gauche, p.texte, p.cartouche].filter((x): x is string => !!x && x.trim() !== "").join(" ");
}

/** Entier imprimé sur une palette d'heure ou de minute (« 14. », « 05 »). */
function nombre(texte: string): number | null {
  const x = /^\s*(\d{1,2})\s*\.?\s*$/.exec(texte);
  return x ? Number(x[1]) : null;
}

/** Mots de la plaque de voie choisis à la main, par gare (préférence
 *  `panneau.mots_voie`) ; "" : sans mot. */
let motsChoisis: Readonly<Record<string, string>> = {};

export function definirMotsVoie(mots: Readonly<Record<string, string>>): void {
  motsChoisis = mots;
}

export class Panneau {
  private readonly parCle: ReadonlyMap<string, ModuleVue>;
  private readonly listes = new Map<string, readonly Entree[]>();
  private readonly obsoletes: ReadonlyMap<string, ReadonlySet<number>>;

  constructor(readonly vue: PanneauVue) {
    this.parCle = new Map(vue.modules.map((x) => [x.cle, x]));
    this.obsoletes = new Map(Object.entries(vue.obsoletes).map(([cle, l]) => [cle, new Set(l)]));
  }

  /** Modules dans l'ordre du message. */
  get modules(): readonly ModuleVue[] {
    return this.vue.modules;
  }

  get estSierre(): boolean {
    return this.vue.id === ID_SIERRE;
  }

  /** Mot de la plaque choisi à la main ; null : celui de la gare. */
  get motChoisi(): string | null {
    return motsChoisis[this.vue.gare] ?? null;
  }

  /** Mot dessiné sur la plaque de voie ; null : aucun. */
  get motVoie(): string | null {
    return (this.motChoisi ?? this.vue.mot_voie) || null;
  }

  module(cle: string): ModuleVue {
    const x = this.parCle.get(cle);
    if (!x) throw new Error(`module inconnu : ${cle}`);
    return x;
  }

  a(cle: string): boolean {
    return this.parCle.has(cle);
  }

  /** Libellé d'un module dans la langue de l'interface. */
  libelle(cle: string): string {
    return rendre(this.module(cle).nom);
  }

  neutre(cle: string): number {
    return this.module(cle).neutre;
  }

  neutres(): number[] {
    return this.modules.map((x) => x.neutre);
  }

  /** Dessin de la position (null : position inconnue, palette vide). */
  rendu(cle: string, pos: number | null): PaletteVue | null {
    if (pos === null || pos < 0) return null;
    return this.vue.palettes[cle]?.[pos] ?? null;
  }

  obsolete(cle: string, pos: number): boolean {
    return this.obsoletes.get(cle)?.has(pos) ?? false;
  }

  /** État choisi à la main (vrai : rendue obsolète) ; null : celui du tableau. */
  obsoletePerso(cle: string, pos: number): boolean | null {
    return this.vue.obsoletes_perso[cle]?.[String(pos)] ?? null;
  }

  /** Palettes dont l'état a été changé à la main. */
  get changees(): number {
    return Object.values(this.vue.obsoletes_perso).reduce((n, m) => n + Object.keys(m).length, 0);
  }

  /** Texte d'une position : le texte imprimé n'est jamais traduit ; seuls le
   *  sont les cas spéciaux. Palette non décrite : son numéro. */
  texte(cle: string, pos: number): string {
    if (this.estSierre) return texteSierre(cle as Cle, pos);
    if (pos === POSITION_ABSENTE) return t("palette.absent");
    if (pos === this.neutre(cle)) return t("palette.neutre");
    const p = this.rendu(cle, pos);
    if (!p?.connue) return t("palette.numero", { n: pos });
    return nomPalette(p) || t("palette.vide");
  }

  /** Lignes de la liste déroulante d'un module, comme entrees_champ
   *  (fia_gui.py) : neutre, module absent, puis les palettes ; les minutes dans
   *  l'ordre des minutes ; une palette vide n'est pas proposée. */
  entrees(cle: string): readonly Entree[] {
    if (this.estSierre) return tables.entrees[cle as Cle];
    let l = this.listes.get(cle);
    if (!l) this.listes.set(cle, (l = this.construireEntrees(cle)));
    return l;
  }

  private construireEntrees(cle: string): Entree[] {
    const mod = this.module(cle);
    const palettes: (Entree & { rang: number })[] = [];
    for (const p of this.vue.palettes[cle] ?? []) {
      if (p.position === mod.neutre) continue;
      const numero = `#${p.position}`;
      if (!p.connue) {
        palettes.push({ position: p.position, legende: numero, recherche: `${numero} ${p.position}`, rang: p.position });
        continue;
      }
      const nom = nomPalette(p);
      if (!nom) continue;
      const n = mod.fonction === "heure" || mod.fonction === "minute" ? nombre(p.texte) : null;
      // un pictogramme « [avion] » se trouve par son mot
      const cherche = normaliser(sansCrochets(nom));
      // « S 3 » se trouve aussi par « S3 »
      const serre = p.zone_gauche || p.cartouche ? cherche.replace(/ /g, "") : "";
      const recherche = [cherche, serre, numero, n === null ? "" : String(n)].filter((x) => x !== "").join(" ");
      palettes.push({ position: p.position, legende: numero, recherche, rang: n ?? 100 + p.position });
    }
    if (mod.fonction === "minute") palettes.sort((a, b) => a.rang - b.rang);
    return [
      { position: mod.neutre, legende: "neutre", recherche: "neutre vide" },
      { position: POSITION_ABSENTE, legende: "@", recherche: "module absent hors service @" },
      ...palettes.map(({ position, legende, recherche }) => ({ position, legende, recherche })),
    ];
  }

  /** Largeur d'une palette aux proportions réelles du module. */
  largeur(cle: string, hauteur: number): number {
    const x = this.module(cle);
    return Math.round((hauteur * x.largeur_mm) / x.hauteur_mm);
  }

  /** Premier module d'une fonction (heure et minute de « Maintenant »). */
  premier(fonction: FonctionModule): ModuleVue | null {
    return this.modules.find((x) => x.fonction === fonction && x.textes) ?? null;
  }

  /** Position qui porte ce nombre : la palette valable d'abord. */
  positionNombre(cle: string, valeur: number): number | null {
    if (this.estSierre && cle === "minute") return positionMinute(valeur);
    const trouvees = (this.vue.palettes[cle] ?? []).filter((p) => p.connue && nombre(p.texte) === valeur).map((p) => p.position);
    return trouvees.find((p) => !this.obsolete(cle, p)) ?? trouvees[0] ?? null;
  }

  /** « Via 2 : Ne montez pas · Destination : svpl. » ; tout au neutre : vide. */
  resume(positions: readonly (number | null)[]): string {
    return this.modules
      .flatMap((x, i) => {
        const p = positions[i];
        if (p === undefined || p === null || p === x.neutre) return [];
        return [t("apercu.module", { module: rendre(x.nom), texte: this.texte(x.cle, p) })];
      })
      .join(" · ");
  }

  /** Textes réels des palettes BINI : « Ne montez pas · svpl. ». */
  textesBini(): string {
    return this.vue.bini_palettes.map((v) => this.texte(v.module, v.position)).join(" · ");
  }

  /** « Sierre/Siders, voie 3 ». */
  nom(): string {
    return rendre(this.vue.nom);
  }
}

const FONCTIONS: Record<Cle, FonctionModule> = {
  heure: "heure", minute: "minute", retard: "retard", categorie: "categorie",
  via1: "via", remarque: "remarque", via2: "via", destination: "destination",
};

/** Vue de Sierre reconstruite depuis les tables exportées du Python. */
export function vueSierre(): PanneauVue {
  const D = tables.disposition;
  const voie = D.numero_voie;
  const [debut, fin] = D.cache_ligne1;
  return {
    id: ID_SIERRE,
    gare: "Sierre/Siders",
    type: "P5v(3)",
    voies: [voie],
    voie,
    mot_voie: D.mot_voie,
    variante: null,
    etat: "essaye",
    textes: true,
    bini: true,
    id_api: 8501509,
    lieu: null,
    remarque: null,
    refus: null,
    nom: m("panneau.nom", { gare: "Sierre/Siders", voie }),
    ordre_prouve: true,
    ordre_confirme: true,
    // l'empreinte vient du Rust ; Sierre ne demande jamais d'accord
    cle_ordre: ID_SIERRE,
    ecritures: true,
    bloque: null,
    lignes: 3,
    sans_plaque: false,
    places_vides: [{ ligne: 0, x_mm: debut, largeur_mm: fin - debut }],
    modules: CHAMPS.map((c) => {
      const [ligne, x_mm, largeur_mm] = D.modules[c.cle];
      return {
        cle: c.cle,
        nom: m(`module.${c.cle}`),
        fonction: FONCTIONS[c.cle],
        numero: c.cle === "via2" ? 2 : 1,
        ligne,
        x_mm,
        y_mm: ligne * (D.haut_module_mm + D.ecart_mm),
        largeur_mm,
        hauteur_mm: D.haut_module_mm,
        positions: c.positions,
        neutre: c.positions - 1,
        textes: true,
      };
    }),
    palettes: Object.fromEntries(CHAMPS.map((c) => [c.cle, tables.palettes[c.cle].map((p) => ({ zone_gauche_fond: null, zone_gauche_texte: null, ...p, connue: true }))])),
    obsoletes: Object.fromEntries(CHAMPS.map((c) => [c.cle, [...tables.obsoletes[c.cle]]])),
    obsoletes_perso: {},
    bini_palettes: [
      { module: "via2", position: 3 },
      { module: "destination", position: 1 },
    ],
    raison_bini: null,
    r4_attendu: tables.config_r4_attendue,
  };
}

let courant = new Panneau(vueSierre());

/** Le tableau courant (dessin, listes, relecture, composition). */
export function panneau(): Panneau {
  return courant;
}

/** Enregistré par le Rust à la place d'un choix illisible : il répond ensuite
 *  « introuvable », l'écran dit qu'aucun tableau n'est choisi. */
export const ID_A_CHOISIR = "choix-a-refaire";

export function changerPanneau(vue: PanneauVue): Panneau {
  // « ? » : choix illisible à ce lancement même
  const aChoisir = vue.bloque?.cle === "panneau.introuvable" && [ID_A_CHOISIR, "?"].includes(String(vue.bloque.params?.["id"]));
  courant = new Panneau(aChoisir ? { ...vue, bloque: m("panneau.aucun_choisi") } : vue);
  return courant;
}
