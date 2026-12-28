// Durée de l'affichage : « Sans limite », ou un nombre de minutes. Une seule
// préférence (0 = sans limite). Le nombre n'est écrit qu'à la sortie du champ
// ou avec Entrée : rien ne change pendant qu'on tape.

import { h } from "../dom";
import { t } from "../i18n";
import { definition } from "../preferences";
import { champNombre, type ChampNombre } from "./nombre";
import type { Source } from "./reglage";
import { Segmente } from "./segmente";

/** Proposée la première fois qu'on choisit « Limitée ». */
const MINUTES_PROPOSEES = 30;

type Mode = "sans_limite" | "limitee";

export class ControleDuree {
  readonly element: HTMLElement;
  readonly champ: ChampNombre;
  private readonly mode: Segmente<Mode>;
  private readonly unite = h("span", {});
  private readonly minutes: HTMLElement;
  /** Dernier nombre choisi : retrouvé après un passage par « Sans limite ». */
  private dernier = MINUTES_PROPOSEES;

  constructor(cle: string, private readonly source: Source) {
    this.mode = new Segmente<Mode>(
      [
        { valeur: "sans_limite", texte: "", info: "info.duree.sans_limite" },
        { valeur: "limitee", texte: "", info: "info.duree.limitee" },
      ],
      "sans_limite",
      "",
      (v) => source.ecrire(v === "limitee" ? this.dernier : 0),
    );
    this.champ = champNombre({ mini: 1, maxi: definition(cle)?.max ?? 1440, defaut: MINUTES_PROPOSEES, id: "duree-affichage", auChangement: (v) => source.ecrire(v) });
    this.minutes = h("span", { class: "ligne serree" }, this.champ.element, this.unite);
    this.element = h("div", { class: "ligne serree controle-duree" }, this.mode.element, this.minutes);
    source.abonner(() => this.rafraichir());
    this.traduire();
  }

  private rafraichir(): void {
    const v = Number(this.source.lire());
    if (v > 0) this.dernier = v;
    this.mode.definir(v > 0 ? "limitee" : "sans_limite");
    this.minutes.hidden = v === 0;
    this.champ.definir(this.dernier);
  }

  traduire(): void {
    this.mode.element.setAttribute("aria-label", t("reglage.affichage.duree_min"));
    this.mode.renommer({ sans_limite: t("reglage.affichage.duree_min.0"), limitee: t("reglage.affichage.duree_min.limitee") });
    this.champ.input.setAttribute("aria-label", t("reglage.affichage.duree_min.champ"));
    this.champ.traduire();
    this.unite.textContent = t("commun.minutes");
    this.rafraichir();
  }
}
