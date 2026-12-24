// Sélecteur d'un module de « Composer l'affichage » : un bouton qui montre la
// palette choisie, dessinée comme sur le tableau, et une liste déroulante des
// palettes du champ avec recherche (« laus » -> Lausanne) et clavier
// (↑ ↓ Pg↑ Pg↓ Entrée Tab Échap ; une lettre tapée sur le bouton ouvre la
// liste et devient la recherche). Portage de SelecteurPalette et
// ListePalettes (fia_gui.py) ; la molette et le pavé tactile sont gérés par
// WebView2.

import { h, icone } from "../dom";
import { t } from "../i18n";
import { filtrerEntrees } from "../palettes/filtre";
import type { Mesureur } from "../palettes/ajuster";
import { dessiner, planPalette, preparerCanvas } from "../palettes/rendu";
import { largeurPalette, legende, libelle, neutre, tables, textePosition, type Cle, type Entree } from "../tables";
import { basEntete, calqueOuvert, fermerCalque, ouvrirCalque, placerSous } from "./calques";
import { echelle } from "../apparence/theme";

const D = tables.disposition;
const ENTETE_LISTE = 30 + 3 * 8; // champ de recherche et marges (px)

/** Taille (px) d'une mesure des tables, à l'échelle de la taille du texte :
 *  les palettes grandissent avec le texte (même dessin, autre taille). */
function px(base: number): number {
  return Math.round(base * echelle());
}

export function dessinerPalette(canvas: HTMLCanvasElement, m: Mesureur, cle: Cle, pos: number | null, hauteur: number): void {
  const w = largeurPalette(cle, hauteur);
  const ctx = preparerCanvas(canvas, w, hauteur);
  if (ctx) dessiner(ctx, planPalette(m, 0, 0, w, hauteur, cle, pos));
}

export class SelecteurPalette {
  readonly bouton: HTMLButtonElement;
  readonly entrees: readonly Entree[];
  position: number;
  private readonly canvas: HTMLCanvasElement;
  private readonly numero: HTMLSpanElement;

  constructor(
    readonly cle: Cle,
    private readonly mesureur: Mesureur,
    private readonly liste: ListePalettes,
    private readonly auChangement: () => void,
  ) {
    this.entrees = tables.entrees[cle];
    this.position = neutre(cle);
    this.canvas = h("canvas", { "aria-hidden": "true" });
    this.numero = h("span", { class: "numero" });
    this.bouton = h(
      "button",
      {
        type: "button",
        class: "selecteur",
        "aria-haspopup": "listbox",
        "aria-expanded": "false",
        id: `selecteur-${cle}`,
        onclick: () => this.liste.ouvrir(this, ""),
        onkeydown: (e: KeyboardEvent) => this.touche(e),
      },
      this.canvas,
      this.numero,
      icone("chevron_down", undefined, true),
    );
    this.dessiner();
  }

  get entree(): Entree | undefined {
    return this.entrees.find((e) => e.position === this.position);
  }

  /** Choisit une palette (position, comme dans le message) et recompose. */
  choisir(position: number): void {
    this.definir(position);
    this.auChangement();
  }

  /** Change la palette sans prévenir (réglages chargés). */
  definir(position: number): void {
    this.position = position;
    this.dessiner();
  }

  dessiner(): void {
    dessinerPalette(this.canvas, this.mesureur, this.cle, this.position, px(D.haut_palette_bouton));
    const e = this.entree;
    // Nom accessible : libellé du module + texte de la palette (V21) ; le
    // numéro de position n'est affiché que sur demande (réglage, V08).
    const texte = textePosition(this.cle, this.position);
    this.numero.textContent = e ? legende(e) : `#${this.position}`;
    this.bouton.setAttribute("aria-label", t("selecteur.nom", { module: libelle(this.cle), texte, numero: this.position }));
    this.bouton.title = texte;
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
  private readonly boite: HTMLDivElement;
  selecteur: SelecteurPalette | null = null;
  visibles: Entree[] = [];
  surligne = 0;
  private lignes: HTMLDivElement[] = [];

  constructor(private readonly mesureur: Mesureur) {
    this.recherche = h("input", {
      class: "champ",
      type: "text",
      placeholder: t("liste.rechercher"),
      spellcheck: false,
      "aria-label": t("liste.rechercher_nom"),
      "aria-controls": "liste-palettes",
      oninput: () => this.filtrer(false),
      onkeydown: (e: KeyboardEvent) => this.touche(e),
    });
    this.boite = h("div", { role: "listbox", id: "liste-palettes", tabIndex: -1 });
    this.element = h("div", { class: "calque liste-palettes", popover: "manual" }, this.recherche, this.boite);
    document.body.append(this.element);
  }

  ouvert(): boolean {
    return calqueOuvert() === this.element;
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
    this.recherche.value = texte;
    const r = sel.bouton.getBoundingClientRect();
    const place = Math.max(window.innerHeight - r.bottom, r.top - basEntete()) - 16;
    const ligne = px(D.haut_ligne_liste);
    const n = Math.max(3, Math.min(D.lignes_liste_max, Math.floor((place - px(ENTETE_LISTE)) / ligne)));
    this.boite.style.maxHeight = `${Math.min(n, sel.entrees.length) * ligne}px`;
    this.element.style.width = `${Math.max(240, largeurPalette(sel.cle, px(D.haut_palette_liste)) + px(16 + 96))}px`;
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
    this.visibles = filtrerEntrees(sel.entrees, this.recherche.value);
    this.lignes = this.visibles.map((e, i) => {
      const canvas = h("canvas", { "aria-hidden": "true" });
      dessinerPalette(canvas, this.mesureur, sel.cle, e.position, px(D.haut_palette_liste));
      return h(
        "div",
        {
          class: "option-palette",
          role: "option",
          id: `palette-${i}`,
          "aria-selected": e.position === sel.position ? "true" : "false",
          "aria-label": t("liste.option", { texte: textePosition(sel.cle, e.position), numero: legende(e) }),
          onpointermove: () => this.surligner(i, false),
          onclick: () => this.choisir(i),
        },
        canvas,
        legende(e),
      );
    });
    if (this.lignes.length) this.boite.replaceChildren(...this.lignes);
    else this.boite.replaceChildren(h("div", { class: "liste-vide" }, t("liste.aucune")));
    const i = garderChoix ? Math.max(0, this.visibles.findIndex((e) => e.position === sel.position)) : 0;
    this.surligner(i, true);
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

  /** Touche dans le champ de recherche (aussi appelée par les tests). */
  touche(e: Pick<KeyboardEvent, "key" | "preventDefault">): void {
    const page = Math.max(1, D.lignes_liste_max - 1);
    const actions: Record<string, () => void> = {
      ArrowDown: () => this.surligner(this.surligne + 1, true),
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
