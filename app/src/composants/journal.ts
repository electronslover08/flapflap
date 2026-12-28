// Journal repliable : une ligne horodatée par message, en couleur selon le
// niveau ; « Détail (octets) » montre les trames envoyées (->) et reçues (<-),
// chacune dans sa couleur (jetons journal-envoi / journal-reception). Les
// messages sont gardés en codes : au changement de langue, tout le journal est
// réécrit dans la nouvelle langue.

import { h } from "../dom";
import { rendre, t, type Texte } from "../i18n";
import type { Niveau } from "../types";
import { info } from "./infobulle";

/** Au-delà, les lignes les plus anciennes sont retirées (fenêtre ouverte des jours). */
const LIGNES_MAX = 20_000;

/** Classe d'une ligne : niveau, ou sens de la trame pour les octets. */
export function classeLigne(niveau: Niveau, ligne: string): string | undefined {
  if (niveau === "info") return undefined;
  if (niveau === "octets") {
    const l = ligne.trimStart();
    if (l.startsWith("->")) return "envoi";
    if (l.startsWith("<-")) return "reception";
  }
  return niveau;
}

export class Journal {
  readonly element: HTMLElement;
  readonly detail: HTMLInputElement;
  readonly btVider: HTMLButtonElement;
  private readonly texte: HTMLPreElement;
  private readonly libelleDetail: HTMLSpanElement;
  private lignes = 0;
  /** Lignes gardées (préférence journal.lignes_max) ; au-delà, les plus anciennes partent. */
  private max = LIGNES_MAX;
  private entrees: { heure: string; texte: Texte; niveau: Niveau }[] = [];

  constructor(auDetail: (actif: boolean) => void) {
    this.texte = h("pre", { class: "journal-texte", tabIndex: 0, "aria-live": "off" });
    this.detail = h("input", { type: "checkbox", id: "detail-octets", onchange: () => auDetail(this.detail.checked) });
    this.libelleDetail = h("span", {});
    this.btVider = h("button", { type: "button", class: "bouton", onclick: () => this.vider() });
    info(this.btVider, "info.vider_journal");
    this.element = h(
      "section",
      { class: "journal" },
      this.texte,
      h("div", { class: "colonne" }, h("label", { class: "case", for: "detail-octets" }, this.detail, this.libelleDetail), this.btVider),
    );
    this.traduire();
  }

  /** Textes fixes et messages déjà écrits (au changement de langue). */
  traduire(): void {
    this.element.setAttribute("aria-label", t("journal.titre"));
    this.texte.setAttribute("aria-label", t("journal.titre"));
    this.libelleDetail.textContent = t("journal.detail");
    this.btVider.textContent = t("journal.vider");
    if (!this.entrees.length) return;
    const enBas = this.enBas();
    this.texte.replaceChildren();
    this.lignes = 0;
    for (const e of this.entrees) this.ecrire(e.heure, e.texte, e.niveau);
    if (enBas) this.texte.scrollTop = this.texte.scrollHeight;
  }

  ajouter(heure: string, texte: Texte, niveau: Niveau): void {
    const enBas = this.enBas();
    this.entrees.push({ heure, texte, niveau });
    if (this.entrees.length > this.max) this.entrees.shift();
    this.ecrire(heure, texte, niveau);
    if (enBas) this.texte.scrollTop = this.texte.scrollHeight;
  }

  private enBas(): boolean {
    return this.texte.scrollTop + this.texte.clientHeight >= this.texte.scrollHeight - 4;
  }

  private ecrire(heure: string, texte: Texte, niveau: Niveau): void {
    const morceaux = rendre(texte).split(/\r?\n/);
    for (const l of morceaux.length ? morceaux : [""]) {
      this.texte.append(h("span", { class: classeLigne(niveau, l) }, `${heure}  ${l}\n`));
      this.lignes++;
    }
    while (this.lignes > this.max && this.texte.firstChild) {
      this.texte.firstChild.remove();
      this.lignes--;
    }
  }

  definirMax(n: number): void {
    this.max = n;
    if (this.entrees.length > n) this.entrees.splice(0, this.entrees.length - n);
    while (this.lignes > n && this.texte.firstChild) {
      this.texte.firstChild.remove();
      this.lignes--;
    }
  }

  vider(): void {
    this.texte.replaceChildren();
    this.lignes = 0;
    this.entrees = [];
  }

  /** Texte complet (tests, export). */
  contenu(): string {
    return this.texte.textContent ?? "";
  }
}

/** Heure locale « HH:MM:SS » (messages nés dans l'interface). */
export function heureLocale(d = new Date()): string {
  return [d.getHours(), d.getMinutes(), d.getSeconds()].map((n) => String(n).padStart(2, "0")).join(":");
}
