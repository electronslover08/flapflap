// Sélecteur segmenté (groupe de boutons radio) : un clic choisit, les flèches
// gauche/droite déplacent le choix (focus itinérant, comme un radiogroup).
// Remplace le menu « Vue ▾ » (2 clics pour 2 vues, V22).

import { h } from "../dom";

export interface Segment<V extends string> {
  valeur: V;
  texte: string;
}

export class Segmente<V extends string> {
  readonly element: HTMLDivElement;
  private readonly boutons: HTMLButtonElement[];
  valeur: V;

  constructor(
    segments: readonly Segment<V>[],
    initiale: V,
    etiquette: string,
    private readonly auChoix: (v: V) => void,
  ) {
    this.valeur = initiale;
    this.boutons = segments.map((s) =>
      h(
        "button",
        {
          type: "button",
          role: "radio",
          "data-valeur": s.valeur,
          onclick: () => this.choisir(s.valeur, true),
          onkeydown: (e: KeyboardEvent) => this.touche(e),
        },
        s.texte,
      ),
    );
    this.element = h("div", { class: "segmente", role: "radiogroup", "aria-label": etiquette }, ...this.boutons);
    this.definir(initiale);
  }

  /** Change le choix affiché sans prévenir. */
  definir(v: V): void {
    this.valeur = v;
    for (const b of this.boutons) {
      const actif = b.dataset.valeur === v;
      b.setAttribute("aria-checked", String(actif));
      b.tabIndex = actif ? 0 : -1;
    }
  }

  /** Libellés (changement de langue). */
  renommer(textes: Record<V, string>): void {
    for (const b of this.boutons) b.textContent = textes[b.dataset.valeur as V];
  }

  private choisir(v: V, prevenir: boolean): void {
    const change = v !== this.valeur;
    this.definir(v);
    if (prevenir && change) this.auChoix(v);
  }

  private touche(e: KeyboardEvent): void {
    const pas = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
    if (!pas) return;
    e.preventDefault();
    const i = this.boutons.findIndex((b) => b.dataset.valeur === this.valeur);
    const b = this.boutons[(i + pas + this.boutons.length) % this.boutons.length];
    if (!b) return;
    this.choisir(b.dataset.valeur as V, true);
    b.focus();
  }
}
