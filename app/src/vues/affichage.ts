// Vue « Affichage » (décision C2, piste 2 « aperçu en bandeau ») : l'aperçu du
// tableau en pleine largeur, puis la composition dont les sélecteurs sont rangés
// comme les modules sur le tableau. En relecture, le tableau relu (R2) est
// dessiné à côté ou dessous et les écarts sont listés en texte (V20). Trame et
// hexa sont dans « Détails techniques » repliables.

import { h, icone } from "../dom";
import { ApercuTableau } from "../composants/apercu";
import { ListePalettes, SelecteurPalette } from "../composants/selecteur";
import { t } from "../i18n";
import type { Mesureur } from "../palettes/ajuster";
import { RAPPORT } from "../palettes/rendu";
import { CHAMPS, libelle, tables, textePosition, type Cle } from "../tables";

/** Hauteur minimale d'un boîtier (px) : en dessous, la vue défile. */
const MINI = 120;

export interface ActionsAffichage {
  composition: () => void;
  afficher: () => void;
  effacer: () => void;
  lireEtat: () => void;
  maintenant: () => void;
  activerRelecture: () => void;
  detailsBascules: (ouverts: boolean) => void;
}

/** Description d'un affichage pour le Narrateur : « Heure : 14., … ». */
export function decrire(positions: readonly (number | null)[] | null): string {
  if (!positions) return t("apercu.inconnu");
  return CHAMPS.map((c, i) => {
    const p = positions[i];
    return t("apercu.module", { module: libelle(c.cle), texte: p === null || p === undefined ? t("apercu.code_inconnu") : textePosition(c.cle, p) });
  }).join(" ; ");
}

/** Écarts entre l'affichage attendu et le relu (positions null : code inconnu). */
export function ecarts(attendu: readonly number[], relu: readonly (number | null)[]): string[] {
  const sortie: string[] = [];
  CHAMPS.forEach((c, i) => {
    const a = attendu[i];
    const r = relu[i];
    if (a === undefined || r === a) return;
    const lu = r === null || r === undefined ? t("apercu.code_inconnu") : textePosition(c.cle, r);
    sortie.push(t("relu.ecart", { module: libelle(c.cle), relu: lu, attendu: a === undefined ? "" : textePosition(c.cle, a) }));
  });
  return sortie;
}

export class VueAffichage {
  readonly element: HTMLElement;
  readonly selecteurs = {} as Record<Cle, SelecteurPalette>;
  readonly apercu: ApercuTableau;
  readonly relu: ApercuTableau;
  readonly trame: HTMLInputElement;
  readonly hexa: HTMLInputElement;
  readonly erreur: HTMLParagraphElement;
  readonly btAfficher: HTMLButtonElement;
  readonly btEffacer: HTMLButtonElement;
  readonly btEtat: HTMLButtonElement;
  readonly btMaintenant: HTMLButtonElement;
  readonly aideActions: HTMLParagraphElement;
  readonly btDetails: HTMLButtonElement;
  readonly trames: HTMLDivElement;
  readonly grille: HTMLDivElement;
  /** Relecture active (liaison « avec relecture ») : deux boîtiers. */
  relecture = false;
  /** Dernières positions envoyées avec succès (référence des écarts). */
  dernierEnvoi: number[] | null = null;
  positionsRelues: (number | null)[] | null = null;

  private readonly zone: HTMLDivElement;
  private readonly contenu: HTMLDivElement;
  private readonly composition: HTMLElement;
  private readonly figRelu: HTMLElement;
  private readonly attente: HTMLDivElement;
  private readonly etatRelu: HTMLSpanElement;
  private readonly libellesTextes: { el: HTMLElement; cle: Parameters<typeof t>[0] }[] = [];
  /** « Voie 3 · plaque fixe » (paramètre : retraduit dans traduire()). */
  private readonly voie = h("span", { class: "secondaire" });

  constructor(m: Mesureur, liste: ListePalettes, private readonly a: ActionsAffichage) {
    for (const c of CHAMPS) this.selecteurs[c.cle] = new SelecteurPalette(c.cle, m, liste, a.composition);
    const s = this.selecteurs;
    const fixe = (tag: "span" | "h2" | "figcaption" | "summary" | "label", cle: Parameters<typeof t>[0], props: Record<string, unknown> = {}) => {
      const el = h(tag, props);
      this.libellesTextes.push({ el, cle });
      return el;
    };

    // ------------------------------------------------------------ aperçu
    this.apercu = new ApercuTableau(m);
    this.relu = new ApercuTableau(m);
    this.attente = h("div", { class: "attente" });
    this.figRelu = h("figure", { class: "apercu relu", hidden: true }, fixe("figcaption", "apercu.relu"), this.relu.element, this.attente);
    this.zone = h(
      "div",
      { class: "zone-apercus" },
      h("figure", { class: "apercu" }, fixe("figcaption", "apercu.a_envoyer"), this.apercu.element),
      this.figRelu,
    );
    this.etatRelu = h("span", { class: "etat-relu", role: "status" });
    this.trame = h("input", { class: "champ selectionnable", readOnly: true, id: "trame", spellcheck: false });
    this.hexa = h("input", { class: "champ selectionnable", readOnly: true, id: "hexa", spellcheck: false });
    this.trames = h(
      "div",
      { class: "trames", id: "trames", hidden: true },
      fixe("label", "apercu.trame", { class: "secondaire", for: "trame" }),
      this.trame,
      fixe("label", "apercu.hexa", { class: "secondaire", for: "hexa" }),
      this.hexa,
    );
    this.btDetails = h("button", {
      type: "button",
      class: "bouton discret petit",
      "aria-expanded": "false",
      "aria-controls": "trames",
      onclick: () => this.montrerDetails(this.trames.hidden, true),
    });
    // titre, état de la relecture et détails sur une seule ligne : la place
    // verticale va au boîtier (budget à 1100 × 668, journal ouvert)
    const apercus = h(
      "section",
      { class: "apercus", "aria-labelledby": "titre-apercu" },
      h(
        "div",
        { class: "entete-section" },
        fixe("h2", "apercu.titre", { id: "titre-apercu" }),
        this.voie,
        h("span", { class: "fin-entete" }, this.etatRelu, this.btDetails),
      ),
      this.zone,
      this.trames,
    );

    // ------------------------------------------------------------ composition
    this.btEffacer = h("button", { type: "button", class: "bouton", onclick: a.effacer }, icone("eraser"), fixe("span", "affichage.effacer"));
    this.btEtat = h("button", { type: "button", class: "bouton", onclick: a.lireEtat }, icone("arrow_sync"), fixe("span", "affichage.lire_etat"));
    this.btAfficher = h("button", { type: "button", class: "bouton accent", onclick: a.afficher }, icone("send"), fixe("span", "affichage.envoyer"));
    this.btMaintenant = h("button", { type: "button", class: "bouton carre", onclick: a.maintenant }, icone("clock"));
    this.aideActions = h("p", { class: "aide-actions", hidden: true });
    this.erreur = h("p", { class: "erreur", role: "alert", hidden: true });
    const libelleModule = (cle: Cle, texteCle?: Parameters<typeof t>[0]) => {
      const el = h("label", { for: `selecteur-${cle}` });
      if (texteCle) this.libellesTextes.push({ el, cle: texteCle });
      else this.libellesTextes.push({ el, cle: `module.${cle}` as Parameters<typeof t>[0] });
      return el;
    };
    const cellule = (...enfants: Node[]) => h("div", { class: "cellule" }, ...enfants);
    this.grille = h(
      "div",
      { class: "grille-compo" },
      libelleModule("heure", "affichage.depart"),
      cellule(s.heure.bouton, s.minute.bouton, this.btMaintenant, libelleModule("retard"), s.retard.bouton),
      libelleModule("categorie"),
      cellule(s.categorie.bouton),
      libelleModule("via1"),
      cellule(s.via1.bouton),
      libelleModule("remarque"),
      cellule(s.remarque.bouton),
      libelleModule("via2"),
      cellule(s.via2.bouton),
      libelleModule("destination"),
      cellule(s.destination.bouton),
    );
    this.composition = h(
      "section",
      { class: "composition", "aria-labelledby": "titre-composition" },
      h(
        "div",
        { class: "entete-section" },
        fixe("h2", "affichage.composer", { id: "titre-composition" }),
        h("div", { class: "actions" }, this.btEffacer, this.btEtat, this.btAfficher),
      ),
      this.aideActions,
      this.grille,
      this.erreur,
    );

    this.contenu = h("div", { class: "affichage" }, apercus, this.composition);
    this.element = h("div", { class: "vue", id: "vue-affichage" }, this.contenu);
    const observateur = new ResizeObserver(() => this.disposer());
    observateur.observe(this.element);
    observateur.observe(this.composition);
    this.traduire();
  }

  /** Textes fixes (au démarrage et au changement de langue). */
  traduire(): void {
    for (const { el, cle } of this.libellesTextes) el.textContent = t(cle);
    this.voie.textContent = t("apercu.voie", { voie: tables.disposition.numero_voie });
    this.btMaintenant.setAttribute("aria-label", t("affichage.maintenant"));
    this.btMaintenant.title = t("affichage.maintenant");
    for (const s of Object.values(this.selecteurs)) s.dessiner();
    this.montrerDetails(!this.trames.hidden);
    this.majEtatRelu();
    this.decrireApercus();
  }

  /** Positions choisies, dans l'ordre des modules du message. */
  positions(): number[] {
    return CHAMPS.map((c) => this.selecteurs[c.cle].position);
  }

  /** Erreur de composition (affichage impossible) ; vide = aucune. */
  definirErreur(texte: string): void {
    this.erreur.textContent = texte;
    this.erreur.hidden = !texte;
  }

  /** Trame et hexa (« Détails techniques ») montrés ou non. */
  montrerDetails(ouverts: boolean, prevenir = false): void {
    this.trames.hidden = !ouverts;
    this.btDetails.setAttribute("aria-expanded", String(ouverts));
    this.btDetails.replaceChildren(icone(ouverts ? "chevron_down" : "chevron_right", undefined, true), h("span", {}, t("apercu.details")));
    if (prevenir) this.a.detailsBascules(ouverts);
    this.disposer();
  }

  /** Raison pour laquelle les actions sont grisées (V07) ; vide = aucune. */
  definirAide(texte: string): void {
    this.aideActions.textContent = texte;
    this.aideActions.hidden = !texte;
    this.majEtatRelu(); // bouton « Lire l'état » de l'attente : même état que celui des actions
  }

  /** Aperçu « à envoyer » (composition courante). */
  montrerComposition(positions: number[]): void {
    this.apercu.mettreAJour(positions);
    this.decrireApercus();
    this.majEtatRelu();
  }

  /** Liaison avec ou sans relecture : un ou deux boîtiers (V02). */
  definirRelecture(actif: boolean): void {
    this.relecture = actif;
    this.figRelu.hidden = !actif;
    this.zone.classList.toggle("deux", actif);
    if (!actif) this.positionsRelues = null;
    this.majEtatRelu();
    this.disposer();
  }

  /** Positions relues par R2 (null : pas de réponse lisible). */
  mettreAJourRelu(positions: (number | null)[] | null): void {
    this.positionsRelues = positions;
    this.majEtatRelu();
    this.decrireApercus();
  }

  private decrireApercus(): void {
    this.apercu.decrire(t("apercu.module", { module: t("apercu.a_envoyer"), texte: decrire(this.apercu.positions) }));
    this.relu.decrire(t("apercu.module", { module: t("apercu.relu"), texte: decrire(this.positionsRelues) }));
  }

  private majEtatRelu(): void {
    const p = this.positionsRelues;
    const lisible = !!p && p.some((x) => x !== null);
    this.relu.element.hidden = !lisible;
    this.attente.hidden = lisible;
    if (lisible) this.relu.mettreAJour(p);
    const e = this.etatRelu;
    if (!this.relecture) {
      e.dataset.etat = "indisponible";
      e.replaceChildren(
        icone("info"),
        h("span", {}, t("relu.indisponible")),
        h("button", { type: "button", class: "bouton petit", onclick: this.a.activerRelecture }, t("relu.activer")),
      );
      return;
    }
    if (!p) {
      e.dataset.etat = "attente";
      e.replaceChildren(icone("info"), h("span", {}, t("relu.pas_encore")));
      const lire = h("button", { type: "button", class: "bouton", onclick: this.a.lireEtat, disabled: this.btEtat.disabled }, icone("arrow_sync"), t("affichage.lire_etat"));
      this.attente.replaceChildren(h("span", {}, t("relu.comment")), lire);
      return;
    }
    if (!lisible) {
      e.dataset.etat = "ecart";
      e.replaceChildren(icone("warning"), h("span", {}, t("relu.illisible")));
      this.attente.replaceChildren(h("span", {}, t("relu.illisible")));
      return;
    }
    const reference = this.dernierEnvoi ?? this.positions();
    const liste = ecarts(reference, p);
    const base = this.dernierEnvoi ? "envoi" : "composition";
    if (!liste.length) {
      e.dataset.etat = "identique";
      e.replaceChildren(icone("checkmark_circle"), h("span", {}, t(base === "envoi" ? "relu.identique_envoi" : "relu.identique_composition")));
    } else {
      e.dataset.etat = "ecart";
      e.replaceChildren(icone("warning"), h("span", {}, t("relu.ecarts", { n: liste.length, liste: liste.join(" ; ") })));
    }
  }

  /**
   * Taille des boîtiers selon la place : la zone prend la hauteur que lui laisse
   * le reste de la vue (calculée sans dépendre d'elle-même : pas de boucle), et
   * en relecture la disposition (empilée ou côte à côte) qui donne le plus grand
   * boîtier. Aucun vide sous le boîtier (V01, V03).
   */
  disposer(): void {
    const vue = this.element;
    if (vue.hidden || vue.clientWidth < 2) return;
    // composition trop large pour 4 colonnes : une seule colonne de sélecteurs
    this.grille.classList.remove("etroite");
    if (this.grille.scrollWidth > this.grille.clientWidth + 1) this.grille.classList.add("etroite");

    const st = getComputedStyle(vue);
    const pad = Number.parseFloat(st.paddingTop) + Number.parseFloat(st.paddingBottom);
    const autres = this.contenu.offsetHeight - this.zone.offsetHeight;
    const dispo = Math.max(MINI, vue.clientHeight - pad - autres - 1);
    const ecart = Number.parseFloat(getComputedStyle(this.zone).rowGap) || 12;
    // légendes « À envoyer » / « Relu » seulement quand il y a deux boîtiers
    const legende = this.relecture ? (this.zone.querySelector("figcaption")?.offsetHeight ?? 16) + 4 : 0;
    const w = (this.zone.parentElement?.clientWidth ?? this.zone.clientWidth) - 1;
    let hb: number; // hauteur d'un boîtier
    let coteACote = false;
    if (!this.relecture) {
      hb = Math.min(w / RAPPORT, dispo - legende);
    } else {
      const empile = Math.min(w / RAPPORT, (dispo - ecart) / 2 - legende);
      const cote = Math.min((w - ecart) / 2 / RAPPORT, dispo - legende);
      // côte à côte sauf si l'empilement agrandit nettement le boîtier (≥ 15 %)
      coteACote = empile < cote * 1.15;
      hb = coteACote ? cote : empile;
    }
    hb = Math.max(MINI, Math.floor(hb));
    const wb = Math.floor(hb * RAPPORT);
    const hauteur = coteACote || !this.relecture ? hb + legende : 2 * (hb + legende) + ecart;
    const largeur = coteACote ? 2 * wb + ecart : wb;
    this.zone.classList.toggle("cote-a-cote", coteACote);
    // zone à la taille exacte des boîtiers, alignée à gauche sur le titre
    const hpx = `${hauteur}px`;
    const wpx = `${Math.min(largeur, w)}px`;
    if (this.zone.style.height !== hpx) this.zone.style.height = hpx;
    if (this.zone.style.width !== wpx) this.zone.style.width = wpx;
  }
}
