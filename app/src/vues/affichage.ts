// Vue « Affichage » (décision C2, piste 2 « aperçu en bandeau ») : l'aperçu du
// tableau en pleine largeur, puis la composition dont les sélecteurs sont rangés
// comme les modules sur le tableau choisi (grille.ts). En relecture, le tableau
// relu (R2) est dessiné à côté ou dessous et les écarts sont listés en texte
// (V20). Trame et hexa sont dans « Détails techniques » repliables.
//
// Trois actions principales à droite du titre : BLEU, BINI, Envoyer. Le reste
// est sur sa propre ligne, après elles (suivi.ts). Pendant « Comme en gare »,
// l'aperçu montre le train suivi ; la composition ne change pas.

import { h, icone, unClic } from "../dom";
import { ApercuTableau } from "../composants/apercu";
import { info } from "../composants/infobulle";
import { ListePalettes, SelecteurPalette } from "../composants/selecteur";
import { rendre, t, traduireMessage } from "../i18n";
import type { Mesureur } from "../palettes/ajuster";
import { rapport } from "../palettes/rendu";
import { panneau } from "../panneau";
import { tables } from "../tables";
import type { EtatGare, Envoi, ModuleVue } from "../types";
import { grilleCompo, type CelluleCompo } from "./grille";
import { GARE_ARRETEE, LigneSuivi, type ActionsSuivi, type LiaisonOuverte } from "./suivi";

/** Hauteur minimale d'un boîtier (px) : en dessous, la vue défile. */
const MINI = 120;

export interface ActionsAffichage extends ActionsSuivi {
  composition: () => void;
  afficher: () => void;
  /** Tout au bleu. */
  effacer: () => void;
  bini: () => void;
  /** Tableau introuvable : ouvre Paramètres > Gare et tableau. */
  choisirPanneau: () => void;
  lireEtat: () => void;
  maintenant: () => void;
  activerRelecture: () => void;
  detailsBascules: (ouverts: boolean) => void;
}

/** Description d'un affichage pour le Narrateur : « Heure : 14., … ». */
export function decrire(positions: readonly (number | null)[] | null): string {
  if (!positions) return t("apercu.inconnu");
  const tableau = panneau();
  return tableau.modules
    .map((c, i) => {
      const p = positions[i];
      return t("apercu.module", { module: rendre(c.nom), texte: p === null || p === undefined ? t("apercu.code_inconnu") : tableau.texte(c.cle, p) });
    })
    .join(" ; ");
}

/** Écarts entre l'affichage attendu et le relu (positions null : code inconnu). */
export function ecarts(attendu: readonly number[], relu: readonly (number | null)[]): string[] {
  const sortie: string[] = [];
  const p = panneau();
  p.modules.forEach((c, i) => {
    const a = attendu[i];
    const r = relu[i];
    if (a === undefined || r === a) return;
    const lu = r === null || r === undefined ? t("apercu.code_inconnu") : p.texte(c.cle, r);
    sortie.push(t("relu.ecart", { module: rendre(c.nom), relu: lu, attendu: p.texte(c.cle, a) }));
  });
  return sortie;
}

export class VueAffichage {
  readonly element: HTMLElement;
  /** Un sélecteur par module du tableau choisi, dans l'ordre du message. */
  selecteurs = new Map<string, SelecteurPalette>();
  /** Tableau dont ce sont les sélecteurs. */
  private tableau = "";
  readonly apercu: ApercuTableau;
  readonly relu: ApercuTableau;
  readonly trame: HTMLInputElement;
  readonly hexa: HTMLInputElement;
  readonly erreur: HTMLParagraphElement;
  readonly btAfficher: HTMLButtonElement;
  readonly btEffacer: HTMLButtonElement;
  readonly btBini: HTMLButtonElement;
  readonly btEtat: HTMLButtonElement;
  readonly btMaintenant: HTMLButtonElement;
  /** « Au tableau : … », « Comme en gare » et son bandeau. */
  readonly suivi: LigneSuivi;
  readonly btDetails: HTMLButtonElement;
  readonly trames: HTMLDivElement;
  readonly grille: HTMLDivElement;
  /** Relecture active (liaison « avec relecture ») : deux boîtiers. */
  relecture = false;
  /** Dernier affichage parti, à la main ou par le suivi (référence des écarts). */
  dernierEnvoi: Envoi | null = null;
  /** Tableau connecté : « Au tableau : … » a un sens. */
  private connecte = false;
  /** Lues APRÈS `dernierEnvoi` : une lecture d'avant ne dit rien de lui. */
  positionsRelues: (number | null)[] | null = null;

  private readonly zone: HTMLDivElement;
  /** Tableau enregistré introuvable : à la place de l'aperçu et des sélecteurs,
   *  qui seraient ceux d'un autre. */
  private readonly introuvable = h("div", { class: "tableau-introuvable", role: "alert", hidden: true });
  private readonly contenu: HTMLDivElement;
  private readonly composition: HTMLElement;
  private readonly figRelu: HTMLElement;
  private readonly attente: HTMLDivElement;
  private readonly etatRelu: HTMLSpanElement;
  private readonly libellesTextes: { el: HTMLElement; cle: Parameters<typeof t>[0] }[] = [];
  /** « Sierre/Siders, voie 3 · P5v(3) » (retraduit dans traduire()). */
  private readonly voie = h("span", { class: "secondaire" });
  /** L'aperçu montre le train suivi, pas la composition. */
  private readonly legendeApercu = h("figcaption", {});
  private readonly badgeGare = h("span", { class: "badge", hidden: true });
  /** Libellés des modules : reconstruits avec la grille. */
  private libellesModules: { el: HTMLElement; texte: () => string }[] = [];

  constructor(private readonly m: Mesureur, private readonly liste: ListePalettes, private readonly a: ActionsAffichage, simulateur = false) {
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
      h("figure", { class: "apercu" }, this.legendeApercu, this.apercu.element),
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
    this.btEtat = h("button", { type: "button", class: "bouton petit", onclick: a.lireEtat, hidden: true }, icone("arrow_sync", undefined, true), fixe("span", "affichage.lire_etat"));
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
        this.badgeGare,
        h("span", { class: "fin-entete" }, this.etatRelu, this.btEtat, this.btDetails),
      ),
      this.zone,
      this.introuvable,
      this.trames,
    );

    // ------------------------------------------------------------ composition
    // carré du vrai bleu des palettes (couleur des tables, jamais thémée)
    const bleu = h("span", { class: "carre-palette", "aria-hidden": "true" });
    bleu.style.setProperty("--palette", tables.couleurs.bleu_cff);
    this.btEffacer = h("button", { type: "button", class: "bouton", onclick: unClic(a.effacer) }, bleu, fixe("span", "affichage.effacer"));
    this.btBini = h("button", { type: "button", class: "bouton", onclick: unClic(a.bini) }, icone("prohibited"), fixe("span", "affichage.bini"));
    this.btAfficher = h("button", { type: "button", class: "bouton accent", onclick: unClic(a.afficher) }, icone("send"), fixe("span", "affichage.envoyer"));
    this.btMaintenant = h("button", { type: "button", class: "bouton carre", onclick: a.maintenant }, icone("clock"));
    this.suivi = new LigneSuivi(a, simulateur);
    this.erreur = h("p", { class: "erreur", role: "alert", hidden: true });
    this.grille = h("div", { class: "grille-compo" });
    this.composition = h(
      "section",
      { class: "composition", "aria-labelledby": "titre-composition" },
      h(
        "div",
        { class: "entete-section" },
        fixe("h2", "affichage.composer", { id: "titre-composition" }),
        h("div", { class: "actions" }, this.btEffacer, this.btBini, this.btAfficher),
      ),
      this.suivi.element,
      this.grille,
      this.erreur,
    );

    this.contenu = h("div", { class: "affichage" }, apercus, this.composition);
    this.element = h("div", { class: "vue", id: "vue-affichage" }, this.contenu);
    const observateur = new ResizeObserver(() => this.disposer());
    observateur.observe(this.element);
    observateur.observe(this.composition);
    this.construireGrille();
    this.traduire();
  }

  /** Sélecteurs rangés comme les modules du tableau courant. */
  private construireGrille(): void {
    const p = panneau();
    this.tableau = p.vue.id;
    this.libellesModules = [];
    this.selecteurs = new Map(p.modules.map((x) => [x.cle, new SelecteurPalette(x.cle, this.m, this.liste, this.a.composition)]));
    const { colonnes, lignes } = grilleCompo(p);
    const heures = p.modules.filter((x) => x.fonction === "heure");
    const etiquette = (x: ModuleVue, texte: () => string) => {
      const el = h("label", { for: `selecteur-${x.cle}` });
      this.libellesModules.push({ el, texte });
      return el;
    };
    const nom = (x: ModuleVue) => () => rendre(x.nom);
    const contenu = (c: CelluleCompo): HTMLElement[] => {
      const premier = c.modules[0];
      if (!premier) return [];
      if (c.lettres) {
        const dernier = c.modules[c.modules.length - 1] ?? premier;
        const titre = h("span", { class: "nom-cellule" });
        this.libellesModules.push({ el: titre, texte: () => t("affichage.modules_plage", { de: premier.numero, a: dernier.numero }) });
        return [titre, h("div", { class: "cellule rangee" }, ...c.modules.map((x) => this.selecteur(x.cle).bouton))];
      }
      // heure et minute ensemble sous « Départ », comme sur le tableau
      const depart = premier.fonction === "heure" && c.modules[1]?.fonction === "minute";
      const texte = depart ? () => (heures.length > 1 ? t("affichage.depart_n", { n: premier.numero }) : t("affichage.depart")) : nom(premier);
      const enfants: Node[] = [];
      c.modules.forEach((x, i) => {
        if (i > 0 && !(depart && i === 1)) enfants.push(etiquette(x, nom(x)));
        enfants.push(this.selecteur(x.cle).bouton);
        if (depart && i === 1 && premier === heures[0]) enfants.push(this.btMaintenant);
      });
      return [etiquette(premier, texte), h("div", { class: "cellule" }, ...enfants)];
    };
    const elements: HTMLElement[] = [];
    for (const ligne of lignes) {
      const lettres = ligne[0]?.lettres === true;
      for (let c = 0; c < (lettres ? 1 : colonnes); c++) {
        const cellule = ligne.find((x) => x.colonne === c);
        // place sans module : les cellules suivantes restent dans leur colonne
        elements.push(...(cellule ? contenu(cellule) : [h("span", { class: "sans-module" }), h("span", { class: "sans-module" })]));
      }
    }
    this.grille.dataset.colonnes = String(colonnes);
    this.grille.replaceChildren(...elements);
  }

  selecteur(cle: string): SelecteurPalette {
    const s = this.selecteurs.get(cle);
    if (!s) throw new Error(`module inconnu : ${cle}`);
    return s;
  }

  /** Autre tableau choisi : sélecteurs, dessin et relecture repartent de lui. */
  changerPanneau(): void {
    // le train de l'ancien tableau ne se compose pas sur celui-ci
    this.suivi.etat = GARE_ARRETEE;
    this.badgeGare.hidden = true;
    this.dernierEnvoi = null;
    this.positionsRelues = null;
    this.construireGrille();
    this.traduire();
    this.disposer();
    this.apercu.dessiner();
  }

  /** Palettes redessinées (taille du texte, langue, palettes obsolètes). */
  redessinerSelecteurs(): void {
    for (const s of this.selecteurs.values()) s.dessiner();
  }

  /** Textes fixes (au démarrage et au changement de langue). */
  traduire(): void {
    for (const { el, cle } of this.libellesTextes) el.textContent = t(cle);
    for (const { el, texte } of this.libellesModules) el.textContent = texte();
    this.nommerTableau();
    this.majBlocage();
    this.badgeGare.textContent = t("apercu.comme_gare");
    this.btMaintenant.setAttribute("aria-label", t("affichage.maintenant"));
    this.redessinerSelecteurs();
    this.suivi.traduire();
    this.montrerDetails(!this.trames.hidden);
    this.majEtatRelu();
    this.decrireApercus();
  }

  /** Tableau introuvable : rien d'un autre tableau n'est montré à sa place. */
  private majBlocage(): void {
    const m = panneau().vue.bloque;
    this.zone.hidden = this.grille.hidden = this.suivi.element.hidden = m !== null;
    this.introuvable.hidden = m === null;
    this.introuvable.replaceChildren(
      ...(m
        ? [
            icone("error_circle"),
            h("p", {}, traduireMessage(m)),
            info(h("button", { type: "button", class: "bouton accent", onclick: () => this.a.choisirPanneau() }, icone("location"), t("action.panneau")), "info.action_panneau"),
          ]
        : []),
    );
  }

  /** Positions choisies, dans l'ordre des modules du message. */
  positions(): number[] {
    return panneau().modules.map((c) => this.selecteur(c.cle).position);
  }

  /** Remet une composition enregistrée (absente ou hors plage : au bleu). */
  definirComposition(c: Record<string, number | null>): void {
    for (const x of panneau().modules) {
      const pos = c[x.cle];
      this.selecteur(x.cle).definir(typeof pos === "number" && pos >= -1 && pos < x.positions ? pos : x.neutre);
    }
  }

  /** Composition à enregistrer : null pour une palette au bleu. Rien si l'écran
   *  montre encore un autre tableau (dessin du nouveau interrompu). */
  compositionEnregistree(): Record<string, number | null> | null {
    if (this.tableau !== panneau().vue.id) return null;
    return Object.fromEntries(panneau().modules.map((x) => {
      const pos = this.selecteur(x.cle).position;
      return [x.cle, pos === x.neutre ? null : pos];
    }));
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
  definirAide(texte: string, liaison: LiaisonOuverte): void {
    this.connecte = liaison === "tableau";
    this.suivi.definirAide(texte, liaison);
    this.majAuTableau();
    this.majEtatRelu(); // bouton « Lire l'état » de l'attente : même état que celui des actions
  }

  /** Aperçu : la composition courante, ou le train suivi. */
  montrerComposition(): void {
    const e = this.suivi.etat;
    // tableau changé entre-temps : les positions d'un autre ne se dessinent pas
    const suivi = e.actif && e.positions?.length === this.selecteurs.size;
    this.apercu.mettreAJour(suivi ? e.positions : this.positions());
    this.badgeGare.hidden = !suivi;
    this.nommerTableau();
    this.majAuTableau();
    this.decrireApercus();
    this.majEtatRelu();
  }

  /** « Sierre/Siders, voie 3 · P5v(3) » ; pendant le suivi, son badge prend la
   *  place du type : l'en-tête ne passe pas sur deux lignes. */
  private nommerTableau(): void {
    const p = panneau();
    if (p.vue.bloque) return void (this.voie.textContent = "");
    this.voie.textContent = this.badgeGare.hidden ? t("apercu.voie", { panneau: p.nom(), type_panneau: p.vue.type }) : p.nom();
  }

  /** Dernier affichage parti (événement « envoye ») ; null : ce que montre le
   *  tableau n'est plus connu. Dans les deux cas, il reste à relire : `relu`
   *  arrive toujours après `envoye`. */
  definirEnvoi(e: Envoi | null): void {
    this.dernierEnvoi = e;
    this.positionsRelues = null;
    this.majAuTableau();
    this.majEtatRelu();
    this.decrireApercus();
  }

  /** État du suivi « Comme en gare ». */
  definirGare(e: EtatGare): void {
    this.suivi.definirGare(e);
    this.montrerComposition();
    this.disposer();
  }

  /** « Au tableau : … » : seulement si ce n'est pas ce que montre l'aperçu. */
  private majAuTableau(): void {
    const e = this.dernierEnvoi;
    const p = panneau();
    let texte = "";
    if (this.connecte && e && JSON.stringify(e.positions) !== JSON.stringify(this.apercu.positions)) {
      const resume = p.resume(e.positions);
      texte = resume ? t("affichage.au_tableau", { texte: resume }) : t("affichage.au_tableau_bleu");
    }
    this.suivi.definirEnvoi(texte);
  }

  /** Liaison avec ou sans relecture : un ou deux boîtiers (V02). */
  definirRelecture(actif: boolean): void {
    this.relecture = actif;
    this.figRelu.hidden = !actif;
    this.btEtat.hidden = !actif;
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
    // le train suivi part tout seul : il n'est pas « à envoyer »
    const nom = t(this.badgeGare.hidden ? "apercu.a_envoyer" : "apercu.comme_gare");
    this.legendeApercu.textContent = nom;
    this.apercu.decrire(t("apercu.module", { module: nom, texte: decrire(this.apercu.positions) }));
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
        info(h("button", { type: "button", class: "bouton petit", onclick: this.a.activerRelecture }, t("relu.activer")), "info.activer_relecture"),
      );
      return;
    }
    if (!p) {
      e.dataset.etat = "attente";
      e.replaceChildren(icone("info"), h("span", {}, t("relu.pas_encore")));
      const lire = info(h("button", { type: "button", class: "bouton", onclick: this.a.lireEtat }, icone("arrow_sync"), t("affichage.lire_etat")), () => this.btEtat.title);
      lire.disabled = this.btEtat.disabled;
      this.attente.replaceChildren(h("span", {}, t("relu.comment")), lire);
      return;
    }
    if (!lisible) {
      e.dataset.etat = "ecart";
      e.replaceChildren(icone("warning"), h("span", {}, t("relu.illisible")));
      this.attente.replaceChildren(h("span", {}, t("relu.illisible")));
      return;
    }
    const reference = this.dernierEnvoi?.positions ?? this.positions();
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
    if (vue.hidden || vue.clientWidth < 2 || this.zone.hidden) return;
    // composition trop large pour 4 colonnes : une seule colonne de sélecteurs
    this.grille.classList.remove("etroite");
    if (this.grille.scrollWidth > this.grille.clientWidth + 1) this.grille.classList.add("etroite");

    const st = getComputedStyle(vue);
    const pad = Number.parseFloat(st.paddingTop) + Number.parseFloat(st.paddingBottom);
    // ce qui dépasse dans la ligne du suivi descend : l'aperçu garde sa taille,
    // et les boutons principaux leur place
    const autres = this.suivi.auRepos(() => this.contenu.offsetHeight) - this.zone.offsetHeight;
    const forme = rapport(); // largeur / hauteur du boîtier du tableau courant
    const dispo = Math.max(MINI, vue.clientHeight - pad - autres - 1);
    const ecart = Number.parseFloat(getComputedStyle(this.zone).rowGap) || 12;
    // légendes « À envoyer » / « Relu » seulement quand il y a deux boîtiers
    const legende = this.relecture ? (this.zone.querySelector("figcaption")?.offsetHeight ?? 16) + 4 : 0;
    const w = (this.zone.parentElement?.clientWidth ?? this.zone.clientWidth) - 1;
    let hb: number; // hauteur d'un boîtier
    let coteACote = false;
    if (!this.relecture) {
      hb = Math.min(w / forme, dispo - legende);
    } else {
      const empile = Math.min(w / forme, (dispo - ecart) / 2 - legende);
      const cote = Math.min((w - ecart) / 2 / forme, dispo - legende);
      // côte à côte sauf si l'empilement agrandit nettement le boîtier (≥ 15 %)
      coteACote = empile < cote * 1.15;
      hb = coteACote ? cote : empile;
    }
    hb = Math.max(MINI, Math.floor(hb));
    const wb = Math.floor(hb * forme);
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
