// Ligne de la page Paramètres pour un réglage : libellé, aide, contrôle tiré du
// schéma (app/preferences/schema.json : booléen → interrupteur, choix →
// contrôle segmenté ou liste, entier → liste de valeurs usuelles), pastille
// « Modifié » et bouton « Rétablir » quand la valeur diffère du défaut.
// Textes : reglage.<clé>, reglage.<clé>.aide, reglage.<clé>.<valeur>,
// reglage.<clé>.mots (mots de recherche, facultatif).

import { deroulante, h, icone, option } from "../dom";
import { existe, texte, t } from "../i18n";
import { definition, type Preferences } from "../preferences";
import { info, type SourceInfo } from "./infobulle";
import { Segmente } from "./segmente";

/** Où lire et écrire la valeur : une préférence, ou une valeur de l'App
 *  (journal ouvert, gardé dans reglages.json). */
export interface Source {
  lire(): unknown;
  ecrire(v: unknown): void;
  defaut: unknown;
  abonner(f: () => void): () => void;
}

export function sourcePreference(prefs: Preferences, cle: string): Source {
  return {
    lire: () => prefs.get(cle),
    ecrire: (v) => void prefs.set(cle, v),
    defaut: prefs.defaut(cle),
    abonner: (f) => prefs.abonner((c) => c === cle && f()),
  };
}

/** Valeurs proposées pour un entier (la valeur courante est toujours ajoutée). */
const USUELLES: Record<string, number[]> = { "journal.lignes_max": [1000, 2000, 5000, 10000, 20000] };

export class LigneReglage {
  readonly element: HTMLElement;
  private readonly libelle = h("label", { class: "libelle-parametre" });
  private readonly nom = h("span", {});
  private readonly modifie = h("span", { class: "badge badge-modifie", hidden: true });
  private readonly aide = h("p", { class: "legende secondaire" });
  /** Ce qui se passera vraiment, si ce n'est pas ce qui est choisi. */
  private readonly remarque = h("p", { class: "legende remarque-parametre", hidden: true });
  private readonly retablir = h("button", { type: "button", class: "bouton discret carre petit", hidden: true }, icone("arrow_reset", undefined, true));
  private readonly controle: HTMLElement;
  private segmente: Segmente<string> | null = null;
  private champ: HTMLInputElement | HTMLSelectElement | null = null;
  private readonly desabonner: () => void;

  /** `controle` : contrôle fourni par l'App (liste des langues), sinon tiré du schéma. */
  constructor(
    readonly cle: string,
    private readonly source: Source,
    controle?: HTMLElement,
  ) {
    const id = `reglage-${cle.replace(/\W/g, "-")}`;
    this.controle = controle ?? this.creerControle(id);
    const cible = controle?.querySelector("select, input") ?? this.champ;
    if (cible) this.libelle.htmlFor = cible.id || id;
    this.libelle.append(this.nom, this.modifie);
    this.retablir.addEventListener("click", () => this.source.ecrire(structuredClone(this.source.defaut)));
    this.element = h(
      "div",
      { class: "ligne-parametre", "data-cle": cle },
      h("div", { class: "texte-parametre" }, this.libelle, this.aide, this.remarque),
      h("div", { class: "controle-parametre" }, this.controle, this.retablir),
    );
    this.desabonner = this.source.abonner(() => this.rafraichir());
    this.traduire();
  }

  private creerControle(id: string): HTMLElement {
    const d = definition(this.cle);
    const ecrire = (v: unknown) => this.source.ecrire(v);
    // booléen du schéma, ou valeur de l'App sans définition (journal ouvert)
    if (d?.type === "booleen" || (!d && typeof this.source.defaut === "boolean")) {
      const input = h("input", { type: "checkbox", role: "switch", class: "interrupteur", id, onchange: () => ecrire(input.checked) });
      this.champ = input;
      return h("span", { class: "case" }, input);
    }
    if (d?.type === "choix" && d.valeurs && d.valeurs.length <= 4) {
      const numerique = typeof d.valeurs[0] === "number";
      this.segmente = new Segmente<string>(
        d.valeurs.map((v) => ({ valeur: String(v), texte: this.texteValeur(v), info: () => existe(`info.${this.cle}.${String(v)}`) ? texte(`info.${this.cle}.${String(v)}`) : texte(`info.${this.cle}`, { valeur: String(v) }) })),
        String(this.source.lire()),
        "",
        (v) => ecrire(numerique ? Number(v) : v),
      );
      return this.segmente.element;
    }
    const select = h("select", { class: "champ", id, onchange: () => ecrire(d?.type === "entier" ? Number(select.value) : select.value) });
    this.champ = select;
    return deroulante(select);
  }

  /** Valeur impossible pour l'instant : grisée avec sa raison (null : possible). */
  griserValeur(valeur: string, raison: SourceInfo | null): void {
    this.segmente?.griser(valeur, raison);
  }

  definirRemarque(texte: string): void {
    this.remarque.textContent = texte;
    this.remarque.hidden = !texte;
  }

  /** Réglage lié à une option : absent sans elle, recherche comprise. */
  montrer(visible: boolean): void {
    this.element.toggleAttribute("data-absent", !visible);
    this.element.hidden = !visible;
  }

  /** Texte d'une valeur : reglage.<clé>.<valeur>, sinon la valeur elle-même. */
  private texteValeur(v: unknown): string {
    const cle = `reglage.${this.cle}.${String(v)}`;
    return existe(cle) ? texte(cle) : String(v);
  }

  /** Options d'une liste (choix de plus de 4 valeurs, ou entier). */
  private options(): unknown[] {
    const d = definition(this.cle);
    if (d?.type === "entier") {
      const v = Number(this.source.lire());
      return [...new Set([...(USUELLES[this.cle] ?? []), v])].sort((a, b) => a - b);
    }
    return d?.valeurs ?? [];
  }

  rafraichir(): void {
    const v = this.source.lire();
    if (this.segmente) this.segmente.definir(String(v));
    else if (this.champ instanceof HTMLInputElement) this.champ.checked = v === true;
    else if (this.champ instanceof HTMLSelectElement) {
      if (this.champ.options.length !== this.options().length || !definition(this.cle)?.valeurs) {
        this.champ.replaceChildren(...this.options().map((x) => option(String(x), this.texteValeur(x))));
      }
      this.champ.value = String(v);
    }
    const modifie = JSON.stringify(v) !== JSON.stringify(this.source.defaut);
    this.modifie.hidden = !modifie;
    this.retablir.hidden = !modifie;
    this.element.toggleAttribute("data-modifie", modifie);
  }

  traduire(): void {
    this.nom.textContent = texte(`reglage.${this.cle}`);
    this.aide.textContent = existe(`reglage.${this.cle}.aide`) ? texte(`reglage.${this.cle}.aide`) : "";
    this.aide.hidden = !this.aide.textContent;
    this.modifie.textContent = t("parametres.modifie");
    const defaut =
      typeof this.source.defaut === "boolean" ? t(this.source.defaut ? "commun.active" : "commun.desactive") : this.texteValeur(this.source.defaut);
    this.retablir.setAttribute("aria-label", t("parametres.retablir", { valeur: defaut }));
    info(this.retablir, "info.param.retablir");
    const d = definition(this.cle);
    if (this.segmente && d?.valeurs) {
      this.segmente.renommer(Object.fromEntries(d.valeurs.map((v) => [String(v), this.texteValeur(v)])));
      this.segmente.element.setAttribute("aria-label", this.nom.textContent);
    }
    if (this.champ instanceof HTMLSelectElement) this.champ.replaceChildren();
    this.rafraichir();
  }

  /** Texte de recherche : libellé, aide et mots-clés (langue courante). */
  recherche(): string {
    const mots = existe(`reglage.${this.cle}.mots`) ? texte(`reglage.${this.cle}.mots`) : "";
    return `${this.nom.textContent} ${this.aide.textContent} ${mots}`;
  }

  detruire(): void {
    this.desabonner();
  }
}
