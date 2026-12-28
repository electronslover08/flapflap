// Vue « Affichage » : jusqu'à trois tableaux l'un sous l'autre, chacun sur toute
// la largeur. L'aperçu, le tableau relu (R2, en liaison « avec relecture ») et
// le tableau à composer, où un clic sur un module ouvre la liste de ses
// palettes. Ils se partagent la hauteur libre (vues.css) : rien ne défile.
// Trame et hexa sont dans « Détails techniques » repliables.
//
// En bas, dans l'ordre : l'heure réelle, le bandeau (suivi.ts), les actions.
// Pendant « Comme en gare », l'aperçu montre le train suivi ; la composition ne
// change pas.

import { h, icone, unClic } from "../dom";
import { ApercuTableau } from "../composants/apercu";
import { info } from "../composants/infobulle";
import { ListePalettes, SelecteurPalette } from "../composants/selecteur";
import { TableauCompo } from "../composants/tableau_compo";
import { rendre, t, traduireMessage } from "../i18n";
import type { Mesureur } from "../palettes/ajuster";
import { rapport } from "../palettes/rendu";
import { panneau } from "../panneau";
import { tables } from "../tables";
import type { EtatGare, Envoi } from "../types";
import { GARE_ARRETEE, LigneSuivi, type ActionsSuivi, type LiaisonOuverte } from "./suivi";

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
  /** Tableau à composer : un bouton par module. */
  readonly compo: TableauCompo;
  /** Relecture active (liaison « avec relecture ») : un tableau de plus. */
  relecture = false;
  /** Dernier affichage parti, à la main ou par le suivi (référence des écarts). */
  dernierEnvoi: Envoi | null = null;
  /** Tableau connecté : « Au tableau : … » a un sens. */
  private connecte = false;
  /** Lues APRÈS `dernierEnvoi` : une lecture d'avant ne dit rien de lui. */
  positionsRelues: (number | null)[] | null = null;

  /** Tableau enregistré introuvable : à la place des tableaux, qui seraient ceux
   *  d'un autre. */
  private readonly introuvable = h("div", { class: "tableau-introuvable", role: "alert", hidden: true });
  /** Tableau relu : son titre, son état et son dessin, ensemble. */
  private readonly panneauRelu: HTMLElement;
  private readonly attente = h("div", { class: "attente" });
  private readonly etatRelu = h("span", { class: "etat-relu", role: "status" });
  /** « envoi seul » : pourquoi il n'y a pas de tableau relu, et le bouton. */
  private readonly sansRelecture = h("span", { class: "sans-relecture" });
  private readonly libellesTextes: { el: HTMLElement; cle: Parameters<typeof t>[0] }[] = [];
  /** « Sierre/Siders, voie 3 · P5v(3) » (retraduit dans traduire()). */
  private readonly voie = h("span", { class: "secondaire" });
  /** L'aperçu montre le train suivi, pas la composition. */
  private readonly badgeGare = h("span", { class: "badge", hidden: true });

  constructor(m: Mesureur, private readonly liste: ListePalettes, private readonly a: ActionsAffichage, simulateur = false) {
    const fixe = (tag: "span" | "h2" | "label", cle: Parameters<typeof t>[0], props: Record<string, unknown> = {}) => {
      const el = h(tag, props);
      this.libellesTextes.push({ el, cle });
      return el;
    };

    // ------------------------------------------------------------ aperçu
    this.apercu = new ApercuTableau(m, true);
    this.relu = new ApercuTableau(m, true);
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
    const apercus = h(
      "section",
      { class: "bloc", "aria-labelledby": "titre-apercu" },
      h(
        "div",
        { class: "entete-section" },
        fixe("h2", "apercu.titre", { id: "titre-apercu" }),
        this.voie,
        this.badgeGare,
        h("span", { class: "fin-entete" }, this.sansRelecture, this.btDetails),
      ),
      this.apercu.element,
      this.introuvable,
      this.trames,
    );
    this.panneauRelu = h(
      "section",
      { class: "bloc", "aria-labelledby": "titre-relu", hidden: true },
      h("div", { class: "entete-section" }, fixe("h2", "apercu.relu", { id: "titre-relu" }), h("span", { class: "fin-entete" }, this.etatRelu, this.btEtat)),
      this.relu.element,
      this.attente,
    );

    // ------------------------------------------------------------ composition
    // carré du vrai bleu des palettes (couleur des tables, jamais thémée)
    const bleu = h("span", { class: "carre-palette", "aria-hidden": "true" });
    bleu.style.setProperty("--palette", tables.couleurs.bleu_cff);
    this.btEffacer = h("button", { type: "button", class: "bouton", onclick: unClic(a.effacer) }, bleu, fixe("span", "affichage.effacer"));
    this.btBini = h("button", { type: "button", class: "bouton", onclick: unClic(a.bini) }, icone("prohibited"), fixe("span", "affichage.bini"));
    this.btAfficher = h("button", { type: "button", class: "bouton accent", onclick: unClic(a.afficher) }, icone("send"), fixe("span", "affichage.envoyer"));
    this.btMaintenant = h("button", { type: "button", class: "bouton heure-reelle", onclick: a.maintenant }, icone("clock"), fixe("span", "affichage.maintenant"));
    this.suivi = new LigneSuivi(a, simulateur);
    this.erreur = h("p", { class: "erreur", role: "alert", hidden: true });
    this.compo = new TableauCompo(m);
    const composition = h(
      "section",
      { class: "bloc composition", "aria-labelledby": "titre-composition" },
      h("div", { class: "entete-section" }, fixe("h2", "affichage.composer", { id: "titre-composition" }), fixe("span", "affichage.composer_info", { class: "secondaire" })),
      this.compo.element,
      this.btMaintenant,
      this.erreur,
      this.suivi.element,
      h(
        "div",
        { class: "actions" },
        h("div", { class: "actions-gare" }, this.suivi.bouton, this.suivi.etiquetteBini),
        h("div", { class: "actions-envoi" }, this.btEffacer, this.btBini, this.btAfficher),
      ),
    );

    this.element = h("div", { class: "vue", id: "vue-affichage" }, h("div", { class: "affichage" }, apercus, this.panneauRelu, composition));
    this.construireSelecteurs();
    this.traduire();
  }

  /** Un sélecteur par module du tableau courant, posé sur son module. */
  private construireSelecteurs(): void {
    const p = panneau();
    this.tableau = p.vue.id;
    this.selecteurs = new Map(p.modules.map((x) => [x.cle, new SelecteurPalette(x.cle, this.liste, this.a.composition, () => this.dessinerCompo())]));
    this.compo.poser([...this.selecteurs.values()]);
    // hauteur au plus : celle du vrai tableau sur toute la largeur (vues.css)
    this.element.style.setProperty("--forme", rapport(p).toFixed(4));
    this.dessinerCompo();
  }

  private dessinerCompo(): void {
    this.compo.mettreAJour([...this.selecteurs.values()].map((s) => s.position));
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
    this.construireSelecteurs();
    this.traduire();
    this.apercu.dessiner();
  }

  /** Textes des sélecteurs (langue, palettes obsolètes). */
  rafraichirSelecteurs(): void {
    for (const s of this.selecteurs.values()) s.rafraichir();
  }

  /** Les trois tableaux, à la taille de leur place. */
  redessiner(): void {
    for (const x of [this.apercu, this.relu, this.compo]) x.dessiner();
  }

  /** Textes fixes (au démarrage et au changement de langue). */
  traduire(): void {
    for (const { el, cle } of this.libellesTextes) el.textContent = t(cle);
    this.nommerTableau();
    this.majBlocage();
    this.badgeGare.textContent = t("apercu.comme_gare");
    this.compo.nommer(t("affichage.composer"));
    this.rafraichirSelecteurs();
    this.suivi.traduire();
    this.montrerDetails(!this.trames.hidden);
    this.majEtatRelu();
    this.decrireApercus();
  }

  /** Tableau introuvable : rien d'un autre tableau n'est montré à sa place. */
  private majBlocage(): void {
    const m = panneau().vue.bloque;
    for (const x of [this.apercu.element, this.compo.element, this.btMaintenant, this.suivi.element, this.suivi.bouton]) x.hidden = m !== null;
    this.panneauRelu.hidden = m !== null || !this.relecture;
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
  }

  /** Raison pour laquelle les actions sont grisées (V07) ; vide = aucune. */
  definirAide(texte: string, liaison: LiaisonOuverte): void {
    this.connecte = liaison === "tableau";
    this.suivi.definirAide(texte, liaison);
    this.majAuTableau();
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

  /** Liaison avec ou sans relecture : le tableau relu est montré ou non (V02). */
  definirRelecture(actif: boolean): void {
    this.relecture = actif;
    this.btEtat.hidden = !actif;
    if (!actif) this.positionsRelues = null;
    this.majBlocage();
    this.majEtatRelu();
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
    this.apercu.decrire(t("apercu.module", { module: nom, texte: decrire(this.apercu.positions) }));
    this.relu.decrire(t("apercu.module", { module: t("apercu.relu"), texte: decrire(this.positionsRelues) }));
  }

  /** Tout ce qui parle de la relecture reste dans le panneau relu ; tant que
   *  rien n'est relu, c'est écrit à la place du dessin, sans annonce. */
  private majEtatRelu(): void {
    const p = this.positionsRelues;
    const lisible = !!p && p.some((x) => x !== null);
    this.sansRelecture.hidden = this.relecture;
    this.relu.element.hidden = !lisible;
    this.attente.hidden = lisible;
    if (lisible) this.relu.mettreAJour(p);
    const e = this.etatRelu;
    if (!this.relecture) {
      e.dataset.etat = "indisponible";
      e.replaceChildren();
      this.sansRelecture.replaceChildren(
        icone("info"),
        h("span", {}, t("relu.indisponible")),
        info(h("button", { type: "button", class: "bouton petit", onclick: this.a.activerRelecture }, t("relu.activer")), "info.activer_relecture"),
      );
      return;
    }
    if (!p) {
      e.dataset.etat = "attente";
      e.replaceChildren();
      this.attente.replaceChildren(h("span", {}, t("relu.pas_encore")));
      return;
    }
    if (!lisible) {
      e.dataset.etat = "ecart";
      e.replaceChildren(icone("warning"), h("span", {}, t("relu.illisible")));
      this.attente.replaceChildren(h("span", {}, t("relu.comment")));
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
}
