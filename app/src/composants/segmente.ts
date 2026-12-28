// Sélecteur segmenté (groupe de boutons radio) : un clic choisit, les flèches
// gauche/droite déplacent le choix (focus itinérant, comme un radiogroup).
// Remplace le menu « Vue ▾ » (2 clics pour 2 vues, V22).

import { h } from "../dom";
import type { Cle } from "../i18n";
import { griser, info, type SourceInfo } from "./infobulle";

export interface Segment<V extends string> {
  valeur: V;
  texte: string;
  /** Description au survol, et raccourci s'il y en a un. */
  info: SourceInfo;
  touches?: Cle;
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
      info(h(
        "button",
        {
          type: "button",
          role: "radio",
          "data-valeur": s.valeur,
          onclick: () => this.choisir(s.valeur, true),
          onkeydown: (e: KeyboardEvent) => this.touche(e),
        },
        s.texte,
      ), s.info, s.touches),
    );
    this.element = h("div", { class: "segmente", role: "radiogroup", "aria-label": etiquette }, ...this.boutons);
    this.definir(initiale);
  }

  /** Change le choix affiché sans prévenir. */
  definir(v: V): void {
    this.valeur = v;
    for (const b of this.boutons) b.setAttribute("aria-checked", String(b.dataset.valeur === v));
    // un seul arrêt de tabulation : le choix, ou le premier possible s'il est grisé
    const arret = this.boutons.find((b) => b.dataset.valeur === v && !b.disabled) ?? this.boutons.find((b) => !b.disabled);
    for (const b of this.boutons) b.tabIndex = b === arret ? 0 : -1;
  }

  /** Choix impossible pour l'instant : grisé avec sa raison (null : possible). */
  griser(v: V, raison: SourceInfo | null): void {
    for (const b of this.boutons) if (b.dataset.valeur === v) griser(b, raison);
    this.definir(this.valeur);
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
    const possibles = this.boutons.filter((b) => !b.disabled || b.dataset.valeur === this.valeur);
    const i = possibles.findIndex((b) => b.dataset.valeur === this.valeur);
    const b = possibles[(i + pas + possibles.length) % possibles.length];
    if (!b || b.disabled) return;
    this.choisir(b.dataset.valeur as V, true);
    b.focus();
  }
}
