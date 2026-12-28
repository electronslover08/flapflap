// Aperçu d'une face du tableau courant (ou de celui qu'on s'apprête à choisir),
// dessiné comme la liste de sérigraphie : plaque de voie, disposition, couleurs
// des palettes. Toile seule : le titre est en HTML, le fond autour du boîtier
// est transparent. Redessiné à chaque changement de taille.

import { h } from "../dom";
import type { Mesureur } from "../palettes/ajuster";
import { dessiner, planTableau, preparerCanvas } from "../palettes/rendu";
import { panneau, type Panneau } from "../panneau";

export class ApercuTableau {
  /** Zone de dessin (div.toile) ; le canvas la remplit. */
  readonly element: HTMLDivElement;
  readonly canvas: HTMLCanvasElement;
  positions: (number | null)[] | null = null;

  /** Tableau dessiné ; null : le tableau courant. */
  tableau: Panneau | null = null;

  /** `elargi` : le boîtier prend toute la largeur (vue Affichage). */
  constructor(private readonly mesureur: Mesureur, protected readonly elargi = false) {
    this.canvas = h("canvas", { role: "img" });
    this.element = h("div", { class: "toile" }, this.canvas);
    new ResizeObserver(() => this.dessiner()).observe(this.element);
  }

  /** Nom accessible : description du contenu (lu par le Narrateur, V21). */
  decrire(texte: string): void {
    this.canvas.setAttribute("aria-label", texte);
  }

  mettreAJour(positions: (number | null)[] | null): void {
    this.positions = positions;
    this.dessiner();
  }

  dessiner(): void {
    const w = this.element.clientWidth;
    const hh = this.element.clientHeight;
    if (w < 2 || hh < 2) return;
    const ctx = preparerCanvas(this.canvas, w, hh);
    if (!ctx) return;
    ctx.clearRect(0, 0, w, hh);
    dessiner(ctx, planTableau(this.mesureur, w, hh, this.positions, this.tableau ?? panneau(), this.elargi));
  }
}
