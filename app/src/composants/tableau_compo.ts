// Tableau à composer de la vue Affichage : le même dessin que l'aperçu, où
// chaque module est un bouton qui ouvre la liste de ses palettes. Les boutons
// sont transparents, posés exactement sur les modules dessinés (geometrie).

import { h } from "../dom";
import type { Mesureur } from "../palettes/ajuster";
import { geometrie } from "../palettes/rendu";
import { panneau } from "../panneau";
import { tables } from "../tables";
import { ApercuTableau } from "./apercu";
import type { SelecteurPalette } from "./selecteur";

export class TableauCompo extends ApercuTableau {
  /** Dans l'ordre des modules du message. */
  private selecteurs: readonly SelecteurPalette[] = [];
  private readonly zones = h("div", { class: "modules-compo", role: "group" });

  constructor(mesureur: Mesureur) {
    super(mesureur, true);
    // chaque bouton dit son module et sa palette : le dessin n'est pas relu
    this.canvas.removeAttribute("role");
    this.canvas.setAttribute("aria-hidden", "true");
    this.element.classList.add("a-composer");
    this.element.append(this.zones);
    this.zones.style.setProperty("--palette-texte", tables.couleurs.blanc);
    this.zones.style.setProperty("--palette-bord", tables.couleurs.noir);
  }

  /** Nom du groupe de boutons. */
  nommer(texte: string): void {
    this.zones.setAttribute("aria-label", texte);
  }

  /** Autre tableau : ses modules, au clavier dans l'ordre de lecture. */
  poser(selecteurs: readonly SelecteurPalette[]): void {
    this.selecteurs = selecteurs;
    const p = panneau();
    const ordre = [...selecteurs].sort((a, b) => {
      const [x, y] = [p.module(a.cle), p.module(b.cle)];
      return x.ligne - y.ligne || x.x_mm - y.x_mm;
    });
    this.zones.replaceChildren(...ordre.map((s) => s.bouton));
  }

  override dessiner(): void {
    super.dessiner();
    const { clientWidth: w, clientHeight: hh } = this.element;
    if (w < 2 || hh < 2) return;
    const g = geometrie(w, hh, panneau(), this.elargi);
    this.selecteurs.forEach((s, i) => {
      const z = g.modules[i];
      if (!z) return;
      Object.assign(s.bouton.style, { left: `${z.x}px`, top: `${z.y}px`, width: `${z.w}px`, height: `${z.h}px` });
    });
  }
}
