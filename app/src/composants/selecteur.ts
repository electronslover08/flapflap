// Sélecteur d'un module de « Composer l'affichage » : un bouton posé sur le
// module, dans le tableau à composer (tableau_compo.ts dessine la palette
// choisie dessous), et une liste déroulante de ses palettes avec recherche (« laus » -> Lausanne) et clavier
// (↑ ↓ Pg↑ Pg↓ Entrée Tab Échap ; une lettre tapée sur le bouton ouvre la
// liste et devient la recherche). Portage de SelecteurPalette et
// ListePalettes (fia_gui.py) ; la molette et le pavé tactile sont gérés par
// WebView2.
//
// Palettes obsolètes (réglage disposition.palettes_obsoletes) : signalées en
// jaune et en toutes lettres, cachées des listes, ou montrées comme les
// autres. Une case à côté de chaque palette la rend obsolète ou valable à la
// main (Ctrl+Espace au clavier : l'espace seule va à la recherche) ; elle ne
// choisit pas la palette, n'envoie rien et ne ferme pas la liste. La palette
// déjà choisie se montre et se signale toujours, même avec « cacher ».

import { h } from "../dom";
import { t } from "../i18n";
import { filtrerEntrees } from "../palettes/filtre";
import type { Mesureur } from "../palettes/ajuster";
import { dessiner, planPalette, preparerCanvas } from "../palettes/rendu";
import { panneau, type Panneau } from "../panneau";
import { POSITION_ABSENTE, legende, tables, type Entree } from "../tables";
import { basEntete, calqueOuvert, fermerCalque, ouvrirCalque, placerSous } from "./calques";
import { info } from "./infobulle";
import { echelle } from "../apparence/theme";

const D = tables.disposition;
const ENTETE_LISTE = 30 + 3 * 8; // champ de recherche et marges (px)
const PIED_LISTE = 40; // « n palettes obsolètes cachées » (px)
/** À droite du dessin : numéro, marges ; puis la case « obsolète ». */
const NUMERO_LISTE = 16 + 96;
const CASE_LISTE = 112;

export type ModeObsoletes = "afficher" | "signaler" | "cacher";

/** Taille (px) d'une mesure des tables, à l'échelle de la taille du texte :
 *  les palettes grandissent avec le texte (même dessin, autre taille). */
function px(base: number): number {
  return Math.round(base * echelle());
}

export function dessinerPalette(canvas: HTMLCanvasElement, m: Mesureur, cle: string, pos: number | null, hauteur: number, p: Panneau = panneau()): void {
  const w = p.largeur(cle, hauteur);
  const ctx = preparerCanvas(canvas, w, hauteur);
  if (ctx) dessiner(ctx, planPalette(m, 0, 0, w, hauteur, cle, pos, p));
}

/** Étiquette « obsolète » : le jaune des feuilles, comme l'étiquette collée des
 *  modules (couleurs des tables, jamais thémées), à côté du dessin. */
export function marqueObsolete(): HTMLSpanElement {
  const e = h("span", { class: "marque-obsolete" }, t("palette.obsolete"));
  e.style.color = tables.couleurs.noir;
  e.style.backgroundColor = tables.couleurs.jaune_etiquette;
  return e;
}

/** « Marquée obsolète par toi. » : vide si l'état est celui du tableau. */
function etatPerso(cle: string, pos: number): string {
  const perso = panneau().obsoletePerso(cle, pos);
  return perso === null ? "" : `${t(perso ? "info.obsolete.par_toi" : "info.obsolete.valable_par_toi")} `;
}

export class SelecteurPalette {
  readonly bouton: HTMLButtonElement;
  position: number;
  /** Nom du module, montré seulement quand sa palette est vide (bleue). */
  private readonly nom: HTMLSpanElement;
  private readonly numero: HTMLSpanElement;
  private readonly marque: HTMLSpanElement;

  constructor(
    readonly cle: string,
    private readonly liste: ListePalettes,
    /** Palette choisie par l'utilisateur. */
    private readonly auChangement: () => void,
    /** Palette changée, d'où que ça vienne : le tableau est à redessiner. */
    private readonly auDessin: () => void = () => undefined,
  ) {
    this.position = panneau().neutre(cle);
    this.nom = h("span", { class: "nom-module" });
    this.numero = h("span", { class: "numero" });
    this.marque = h("span", { class: "marque", hidden: true });
    this.bouton = h(
      "button",
      {
        type: "button",
        class: "module-compo",
        "aria-haspopup": "listbox",
        "aria-expanded": "false",
        id: `selecteur-${cle}`,
        onclick: () => this.liste.ouvrir(this, ""),
        onkeydown: (e: KeyboardEvent) => this.touche(e),
      },
      this.nom,
      h("span", { class: "marques" }, this.numero, this.marque),
    );
    this.rafraichir();
  }

  get entrees(): readonly Entree[] {
    return panneau().entrees(this.cle);
  }

  get entree(): Entree | undefined {
    return this.entrees.find((e) => e.position === this.position);
  }

  /** Palette obsolète à signaler ? */
  private signale(): boolean {
    return this.liste.mode !== "afficher" && panneau().obsolete(this.cle, this.position);
  }

  /** Choisit une palette (position, comme dans le message) et recompose. */
  choisir(position: number): void {
    this.definir(position);
    this.auChangement();
  }

  /** Change la palette sans prévenir (réglages chargés). */
  definir(position: number): void {
    this.position = position;
    this.rafraichir();
    this.auDessin();
  }

  /** Textes du bouton : nom, numéro, marque « obsolète », description. */
  rafraichir(): void {
    const p = panneau();
    const e = this.entree;
    // Nom accessible : libellé du module + texte de la palette (V21) ; le
    // numéro de position n'est affiché que sur demande (réglage, V08).
    const params = { module: p.libelle(this.cle), texte: p.texte(this.cle, this.position), numero: this.position };
    const signale = this.signale();
    this.nom.textContent = p.libelle(this.cle);
    this.bouton.toggleAttribute("data-vide", this.position === p.neutre(this.cle));
    this.numero.textContent = e ? legende(e) : `#${this.position}`;
    this.marque.hidden = !signale;
    this.marque.replaceChildren(...(signale ? [marqueObsolete()] : []));
    this.bouton.setAttribute("aria-label", t(signale ? "selecteur.nom_obsolete" : "selecteur.nom", params));
    info(this.bouton, () => `${panneau().libelle(this.cle)}\n${this.signale() ? etatPerso(this.cle, this.position) + t("info.selecteur_obsolete") : t("info.selecteur")}`);
  }

  private touche(e: KeyboardEvent): void {
    if (["Enter", "ArrowDown", " ", "F4"].includes(e.key)) {
      e.preventDefault();
      this.liste.ouvrir(this, "");
    } else if (e.key.length === 1 && !e.ctrlKey && !e.altKey && e.key.trim() !== "") {
      e.preventDefault();
      this.liste.ouvrir(this, e.key);
    }
  }
}

/** Liste déroulante des palettes (une seule, partagée par les sélecteurs). */
export class ListePalettes {
  readonly element: HTMLDivElement;
  readonly recherche: HTMLInputElement;
  /** « n palettes obsolètes cachées » et le bouton qui les montre. */
  readonly pied: HTMLDivElement;
  readonly btMontrer: HTMLButtonElement;
  private readonly cachees = h("span", { class: "legende secondaire" });
  /** Changement d'état annoncé aux lecteurs d'écran. */
  private readonly annonce = h("span", { class: "lecteur", role: "status" });
  private readonly boite: HTMLDivElement;
  selecteur: SelecteurPalette | null = null;
  visibles: Entree[] = [];
  surligne = 0;
  mode: ModeObsoletes = "signaler";
  private lignes: HTMLDivElement[] = [];
  /** Obsolètes montrées malgré « cacher », le temps de la liste. */
  private toutMontrer = false;
  /** Palettes dont la case vient de changer : elles restent sous la souris. */
  private readonly touchees = new Set<number>();

  /** `changerObsolete` : inverse l'état d'une palette (enregistré par l'App).
   *  Sans lui, la liste n'a pas de cases. */
  constructor(
    private readonly mesureur: Mesureur,
    private readonly changerObsolete: ((cle: string, position: number) => Promise<void>) | null = null,
  ) {
    this.recherche = h("input", {
      class: "champ",
      type: "text",
      spellcheck: false,
      "aria-controls": "liste-palettes",
      oninput: () => this.filtrer(false),
      onkeydown: (e: KeyboardEvent) => this.touche(e),
    });
    this.boite = h("div", { role: "listbox", id: "liste-palettes", tabIndex: -1 });
    this.btMontrer = info(h("button", { type: "button", class: "bouton petit", onclick: () => this.montrerCachees(), onkeydown: (e: KeyboardEvent) => this.touchePied(e) }), "info.obsolete.montrer");
    this.pied = h("div", { class: "pied-liste", hidden: true }, this.cachees, this.btMontrer);
    this.element = h("div", { class: "calque liste-palettes", popover: "manual" }, this.recherche, this.boite, this.pied, this.annonce);
    document.body.append(this.element);
    this.traduire();
  }

  /** Textes fixes (au démarrage et au changement de langue). */
  traduire(): void {
    this.recherche.placeholder = t("liste.rechercher");
    this.recherche.setAttribute("aria-label", t("liste.rechercher_nom"));
    this.btMontrer.textContent = t("liste.montrer_cachees");
  }

  ouvert(): boolean {
    return calqueOuvert() === this.element;
  }

  /** Les cases se montrent dès que l'état d'une palette sert à quelque chose. */
  private avecCases(): boolean {
    return this.changerObsolete !== null && this.mode !== "afficher";
  }

  /** Ouvre la liste sous le bouton (au-dessus s'il n'y a pas la place) ;
   *  un 2e clic sur le bouton la referme. */
  ouvrir(sel: SelecteurPalette, texte: string): void {
    if (this.ouvert() && this.selecteur === sel && !texte) {
      fermerCalque();
      sel.bouton.focus();
      return;
    }
    this.selecteur = sel;
    this.toutMontrer = false;
    this.touchees.clear();
    this.annonce.textContent = "";
    this.recherche.value = texte;
    const cases = this.avecCases();
    this.recherche.toggleAttribute("aria-keyshortcuts", cases);
    if (cases) this.recherche.setAttribute("aria-keyshortcuts", "Control+Space");
    const r = sel.bouton.getBoundingClientRect();
    const place = Math.max(window.innerHeight - r.bottom, r.top - basEntete()) - 16;
    const ligne = px(D.haut_ligne_liste);
    const fixe = ENTETE_LISTE + (this.mode === "cacher" ? PIED_LISTE : 0);
    const n = Math.max(3, Math.min(D.lignes_liste_max, Math.floor((place - px(fixe)) / ligne)));
    this.boite.style.maxHeight = `${Math.min(n, sel.entrees.length) * ligne}px`;
    const largeur = panneau().largeur(sel.cle, px(D.haut_palette_liste)) + px(NUMERO_LISTE + (this.mode === "afficher" ? 0 : CASE_LISTE));
    this.element.style.width = `${Math.min(window.innerWidth - 16, Math.max(px(240), largeur))}px`;
    this.filtrer(!texte);
    ouvrirCalque(this.element, sel.bouton, () => {
      this.boite.replaceChildren();
      this.lignes = [];
    });
    placerSous(this.element, sel.bouton, 4, basEntete());
    this.recherche.focus();
    this.recherche.setSelectionRange(texte.length, texte.length);
    this.montrer(this.surligne);
  }

  /** Remplace la recherche (comme une frappe au clavier). */
  taper(texte: string): void {
    this.recherche.value = texte;
    this.filtrer(false);
  }

  private filtrer(garderChoix: boolean): void {
    const sel = this.selecteur;
    if (!sel) return;
    const cachee = (e: Entree) =>
      this.mode === "cacher" && !this.toutMontrer && e.position !== sel.position && !this.touchees.has(e.position) && panneau().obsolete(sel.cle, e.position);
    this.visibles = filtrerEntrees(sel.entrees.filter((e) => !cachee(e)), this.recherche.value);
    this.lignes = this.visibles.map((e, i) => this.creerLigne(sel, e, i));
    if (this.lignes.length) this.boite.replaceChildren(...this.lignes);
    else this.boite.replaceChildren(h("div", { class: "liste-vide" }, t("liste.aucune")));
    // celles que la recherche aurait trouvées
    const n = filtrerEntrees(sel.entrees.filter(cachee), this.recherche.value).length;
    this.pied.hidden = n === 0;
    this.cachees.textContent = n ? t("liste.cachees", { n }) : "";
    const i = garderChoix ? Math.max(0, this.visibles.findIndex((e) => e.position === sel.position)) : 0;
    this.surligner(i, true);
  }

  private creerLigne(sel: SelecteurPalette, e: Entree, i: number): HTMLDivElement {
    const p = panneau();
    const canvas = h("canvas", { "aria-hidden": "true" });
    dessinerPalette(canvas, this.mesureur, sel.cle, e.position, px(D.haut_palette_liste));
    const obsolete = this.mode !== "afficher" && p.obsolete(sel.cle, e.position);
    const palette = e.position !== POSITION_ABSENTE && e.position !== p.neutre(sel.cle);
    return h(
      "div",
      {
        class: "option-palette",
        role: "option",
        id: `palette-${i}`,
        "data-position": e.position,
        "aria-selected": e.position === sel.position ? "true" : "false",
        "aria-label": t(obsolete ? "liste.option_obsolete" : "liste.option", { texte: p.texte(sel.cle, e.position), numero: legende(e) }),
        onpointermove: () => this.surligner(i, false),
        onclick: () => this.choisir(i),
      },
      canvas,
      h("span", { class: "legende-palette" }, legende(e)),
      palette && this.avecCases() ? this.creerCase(sel, e, i, obsolete) : obsolete ? marqueObsolete() : null,
    );
  }

  /** Case « obsolète » d'une palette. Elle ne prend jamais le focus (il reste
   *  à la recherche) : le lecteur d'écran lit l'état dans le nom de l'option
   *  et l'annonce du changement. */
  private creerCase(sel: SelecteurPalette, e: Entree, i: number, obsolete: boolean): HTMLElement {
    const boite = h("input", { type: "checkbox", tabIndex: -1 });
    boite.checked = obsolete;
    const zone = h(
      "span",
      {
        class: "case case-obsolete",
        "aria-hidden": "true",
        onmousedown: (x: Event) => x.preventDefault(),
        onclick: (x: Event) => {
          x.preventDefault(); // la case suit l'état enregistré
          x.stopPropagation(); // la palette n'est pas choisie
          void this.basculer(i);
        },
      },
      boite,
      obsolete ? marqueObsolete() : h("span", { class: "marque-obsolete eteinte" }, t("palette.obsolete")),
    );
    return info(zone, () => etatPerso(sel.cle, e.position) + t("raccourci.infobulle", { action: t(obsolete ? "info.obsolete.retirer" : "info.obsolete.marquer"), touches: t("raccourci.obsolete") }));
  }

  /** Rend la palette d'une ligne obsolète, ou valable ; la liste reste ouverte. */
  async basculer(i: number): Promise<void> {
    const sel = this.selecteur;
    const e = this.visibles[i];
    if (!sel || !e || !this.avecCases() || e.position === POSITION_ABSENTE || e.position === panneau().neutre(sel.cle)) return;
    this.touchees.add(e.position);
    const avant = panneau().obsolete(sel.cle, e.position);
    await this.changerObsolete?.(sel.cle, e.position);
    // entre-temps : liste fermée, autre module ou autre recherche
    const j = this.visibles.indexOf(e);
    if (this.selecteur !== sel || !this.ouvert() || j < 0) return;
    const ligne = this.creerLigne(sel, e, j);
    this.lignes[j]?.replaceWith(ligne);
    this.lignes[j] = ligne;
    ligne.classList.toggle("surligne", j === this.surligne);
    const apres = panneau().obsolete(sel.cle, e.position);
    if (apres !== avant) this.annonce.textContent = t(apres ? "liste.devenue_obsolete" : "liste.devenue_valable", { texte: panneau().texte(sel.cle, e.position) });
  }

  /** Obsolètes cachées : montrées jusqu'à la fermeture de la liste. */
  montrerCachees(): void {
    this.toutMontrer = true;
    this.filtrer(true);
    this.recherche.focus();
  }

  private surligner(i: number, montrer: boolean): void {
    if (!this.visibles.length) return;
    const j = Math.max(0, Math.min(this.visibles.length - 1, i));
    this.lignes[this.surligne]?.classList.remove("surligne");
    this.surligne = j;
    this.lignes[j]?.classList.add("surligne");
    this.recherche.setAttribute("aria-activedescendant", `palette-${j}`);
    if (montrer) this.montrer(j);
  }

  private montrer(i: number): void {
    this.lignes[i]?.scrollIntoView({ block: "nearest" });
  }

  private choisir(i: number): void {
    const sel = this.selecteur;
    const e = this.visibles[i];
    if (!sel || !e) return;
    fermerCalque();
    sel.bouton.focus();
    sel.choisir(e.position);
  }

  /** Flèche bas : ligne suivante, puis le bouton des palettes cachées. */
  private descendre(): void {
    if (!this.pied.hidden && this.surligne >= this.visibles.length - 1) this.btMontrer.focus();
    else this.surligner(this.surligne + 1, true);
  }

  private touchePied(e: KeyboardEvent): void {
    if (e.key !== "ArrowUp" && e.key !== "Tab") return;
    e.preventDefault();
    this.recherche.focus();
  }

  /** Touche dans le champ de recherche (aussi appelée par les tests). */
  touche(e: Pick<KeyboardEvent, "key" | "preventDefault"> & { ctrlKey?: boolean }): void {
    if (e.key === " " && e.ctrlKey) {
      e.preventDefault();
      void this.basculer(this.surligne);
      return;
    }
    const page = Math.max(1, D.lignes_liste_max - 1);
    const actions: Record<string, () => void> = {
      ArrowDown: () => this.descendre(),
      ArrowUp: () => this.surligner(this.surligne - 1, true),
      PageDown: () => this.surligner(this.surligne + page, true),
      PageUp: () => this.surligner(this.surligne - page, true),
      Enter: () => this.choisir(this.surligne),
      Tab: () => this.choisir(this.surligne),
      Escape: () => {
        fermerCalque();
        this.selecteur?.bouton.focus();
      },
    };
    const a = actions[e.key];
    if (a) {
      e.preventDefault();
      a();
    }
  }
}
