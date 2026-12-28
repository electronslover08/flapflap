// Page Paramètres (lot 4) : remplace le panneau de 400 px. Navigation des
// sections à gauche, contenu à droite (une section à la fois), recherche dans
// toutes les sections, « Annuler les modifications » (préférences de l'ouverture ;
// ni la gare, ni la connexion),
// « Tout réinitialiser » (confirmation), « Réinitialiser la section ».
// Les sections sont fournies par l'App : contrôles existants déplacés (jamais
// recréés), lignes de réglage tirées du schéma, page Apparence intégrée.

import type { LigneReglage } from "../composants/reglage";
import { h, icone, type Icone } from "../dom";
import { t, texte, type Cle } from "../i18n";
import { info } from "../composants/infobulle";

export interface SectionParametres {
  id: string;
  titre: Cle;
  /** Icône de la navigation (repère visuel, comme les Paramètres de Windows). */
  icone: Icone;
  contenu: HTMLElement;
  /** Lignes de réglage (retraduites, cherchées par libellé, aide et mots-clés). */
  lignes?: LigneReglage[];
  /** Bouton « Réinitialiser la section » s'il est fourni. */
  reinitialiser?: () => void;
  /** Sa description, si la section montre plus que ce que le bouton remet. */
  infoReinit?: Cle;
  /** Appelés quand la section devient visible / cachée (page Apparence). */
  montree?: () => void;
  cachee?: () => void;
}

export interface ActionsParametres {
  quitter(): void;
  /** Avant de montrer une autre section : `suite` quand c'est permis. */
  changerSection(id: string, suite: () => void): void;
  annuler(): void;
  toutReinitialiser(): void;
}

interface Bloc {
  section: SectionParametres;
  bloc: HTMLElement;
  titre: HTMLElement;
  btReinit: HTMLButtonElement | null;
}

/** Texte comparable : sans accents ni majuscules. */
function normal(s: string): string {
  return s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
}

export class PageParametres {
  readonly element: HTMLElement;
  private readonly btRetour = h("button", { type: "button", class: "bouton discret" });
  private readonly titre = h("h2", { class: "sous-titre", id: "titre-parametres" });
  private readonly recherche = h("input", { type: "search", class: "champ recherche-parametres", id: "recherche-parametres", spellcheck: false });
  private readonly libelleRecherche = h("label", { class: "lecteur", for: "recherche-parametres" });
  private readonly btAnnuler = h("button", { type: "button", class: "bouton" });
  private readonly btTout = h("button", { type: "button", class: "bouton" });
  private readonly retour = h("p", { class: "secondaire legende retour-parametres", role: "status" });
  private readonly nav = h("nav", { class: "parametres-nav" });
  private readonly contenu = h("div", { class: "parametres-contenu" });
  private readonly aucun = h("p", { class: "secondaire", hidden: true });
  private readonly boutons = new Map<string, HTMLButtonElement>();
  private readonly blocs = new Map<string, Bloc>();
  private active = "";

  constructor(
    sections: SectionParametres[],
    private readonly actions: ActionsParametres,
  ) {
    this.btRetour.addEventListener("click", () => this.actions.quitter());
    this.btAnnuler.addEventListener("click", () => this.actions.annuler());
    this.btTout.addEventListener("click", () => this.actions.toutReinitialiser());
    info(this.btRetour, "info.retour");
    info(this.btAnnuler, "info.param.annuler");
    info(this.btTout, "info.param.tout");
    this.recherche.addEventListener("input", () => this.filtrer());
    for (const s of sections) {
      const b = h("button", { type: "button", class: "bouton discret onglet-section", "data-section": s.id, onclick: () => this.actions.changerSection(s.id, () => this.montrer(s.id, true)) });
      info(b, () => texte(`info.section.${s.id}`));
      this.boutons.set(s.id, b);
      this.nav.append(b);
      const titre = h("h2", { class: "sous-titre espace", id: `section-${s.id}` });
      const btReinit = s.reinitialiser ? h("button", { type: "button", class: "bouton petit", onclick: () => s.reinitialiser?.() }) : null;
      if (btReinit) info(btReinit, s.infoReinit ?? "info.param.section");
      const entete = h("div", { class: "ligne entete-parametres" }, titre, ...(btReinit ? [btReinit] : []));
      const bloc = h("section", { class: "section-parametres", "data-section": s.id, "aria-labelledby": `section-${s.id}`, hidden: true }, entete, s.contenu);
      this.blocs.set(s.id, { section: s, bloc, titre, btReinit });
      this.contenu.append(bloc);
    }
    this.contenu.append(this.aucun);
    this.element = h(
      "section",
      { class: "page page-parametres", hidden: true, "aria-labelledby": "titre-parametres" },
      h(
        "div",
        { class: "page-entete" },
        this.btRetour,
        this.titre,
        h("span", { class: "espace" }),
        this.libelleRecherche,
        this.recherche,
        this.btAnnuler,
        this.btTout,
      ),
      this.retour,
      h("div", { class: "parametres-corps" }, this.nav, this.contenu),
    );
    this.element.addEventListener("keydown", (e) => {
      // Échap : vide la recherche, puis ferme la page (jamais dans un dialogue)
      if (e.key !== "Escape" || (e.target as HTMLElement).closest("dialog")) return;
      e.preventDefault();
      if (this.recherche.value) {
        this.recherche.value = "";
        this.filtrer();
      } else this.actions.quitter();
    });
    this.traduire();
    this.montrer(sections[0]?.id ?? "", false);
  }

  ouverte(): boolean {
    return !this.element.hidden;
  }

  /** Ouvre la page sur une section (par défaut : la dernière montrée). */
  ouvrir(id = this.active): void {
    this.element.hidden = false;
    this.retour.textContent = "";
    this.recherche.value = "";
    this.filtrer();
    this.montrer(id, false);
    this.boutons.get(this.active)?.focus();
  }

  fermer(): void {
    this.blocs.get(this.active)?.section.cachee?.();
    this.element.hidden = true;
  }

  sectionActive(): string {
    return this.active;
  }

  /** Message sous l'en-tête (annulation, réinitialisation). */
  signaler(texte: string): void {
    this.retour.textContent = texte;
  }

  /** Montre une section (focus sur son titre si demandé). */
  montrer(id: string, focus: boolean): void {
    if (this.recherche.value) {
      this.recherche.value = "";
      this.filtrer();
    }
    const cible = this.blocs.get(id) ?? this.blocs.values().next().value;
    if (!cible) return;
    if (this.active !== cible.section.id) this.blocs.get(this.active)?.section.cachee?.();
    this.active = cible.section.id;
    for (const [sid, b] of this.blocs) b.bloc.hidden = sid !== this.active;
    for (const [sid, b] of this.boutons) b.setAttribute("aria-current", String(sid === this.active));
    if (this.ouverte()) cible.section.montree?.();
    this.contenu.scrollTop = 0;
    if (focus) {
      cible.titre.tabIndex = -1;
      cible.titre.focus();
    }
  }

  /** Recherche : toutes les sections, seulement les blocs qui correspondent. */
  private filtrer(): void {
    const q = normal(this.recherche.value.trim());
    let trouves = 0;
    for (const [sid, b] of this.blocs) {
      // « data-absent » : bloc lié à une option inactive, la recherche ne le montre pas
      const blocs = [...b.bloc.querySelectorAll<HTMLElement>(".ligne-parametre, .groupe-parametres, .section-reglages, .carte-verifiee")].filter((x) => !x.matches("[data-absent]"));
      if (!q) {
        for (const x of blocs) x.hidden = false;
        b.bloc.hidden = sid !== this.active;
        continue;
      }
      const lignes = new Map((b.section.lignes ?? []).map((l) => [l.element, l]));
      let ici = normal(t(b.section.titre)).includes(q);
      // feuilles d'abord : les lignes, et les groupes qui n'en contiennent pas
      for (const x of blocs) {
        if (x.querySelector(".ligne-parametre")) continue;
        const texte = lignes.get(x)?.recherche() ?? x.textContent ?? "";
        x.hidden = !ici && !normal(texte).includes(q);
      }
      for (const x of blocs) {
        const dedans = [...x.querySelectorAll<HTMLElement>(".ligne-parametre")];
        if (!dedans.length) continue;
        // contrôles du groupe hors de ses lignes : trouvés, ils le montrent entier
        const propre = [...x.children].filter((y) => !y.matches(".ligne-parametre") && !y.querySelector(".ligne-parametre"));
        const entier = ici || propre.some((y) => normal(y.textContent ?? "").includes(q));
        if (entier) for (const l of dedans) l.hidden = l.matches("[data-absent]");
        x.hidden = !entier && !dedans.some((l) => !l.hidden);
      }
      ici ||= blocs.some((x) => !x.hidden);
      b.bloc.hidden = !ici;
      if (ici) trouves++;
    }
    for (const [sid, b] of this.boutons) b.setAttribute("aria-current", String(!q && sid === this.active));
    this.aucun.hidden = !q || trouves > 0;
    this.aucun.textContent = t("parametres.aucun_resultat", { texte: this.recherche.value.trim() });
  }

  /** Remplace le contenu d'une section (page Apparence reconstruite à la langue). */
  remplacerContenu(id: string, contenu: HTMLElement): void {
    const b = this.blocs.get(id);
    if (!b) return;
    b.section.contenu.replaceWith(contenu);
    b.section.contenu = contenu;
    if (this.ouverte() && this.active === id) b.section.montree?.();
  }

  /** Textes fixes (au démarrage et au changement de langue). */
  traduire(): void {
    this.btRetour.replaceChildren(icone("chevron_right"), h("span", {}, t("commun.retour")));
    this.titre.textContent = t("entete.parametres");
    this.recherche.placeholder = t("parametres.rechercher");
    this.libelleRecherche.textContent = t("parametres.rechercher");
    this.btAnnuler.textContent = t("parametres.annuler");
    this.btTout.replaceChildren(icone("arrow_reset"), h("span", {}, t("parametres.tout_reinitialiser")));
    this.nav.setAttribute("aria-label", t("parametres.sections"));
    for (const [id, b] of this.blocs) {
      const nom = t(b.section.titre);
      b.titre.textContent = nom;
      this.boutons.get(id)?.replaceChildren(icone(b.section.icone, undefined, true), h("span", {}, nom));
      if (b.btReinit) b.btReinit.replaceChildren(icone("arrow_reset", undefined, true), h("span", {}, t("parametres.reinitialiser_section")));
      for (const l of b.section.lignes ?? []) l.traduire();
    }
    this.filtrer();
  }
}
