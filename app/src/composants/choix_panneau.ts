// Choix du tableau : la gare (recherche sans accents), puis la voie, puis le
// type s'il y en a plusieurs, avec le dessin du tableau avant de valider.
// Employé par l'assistant de démarrage et par Paramètres > Gare et tableau.
//
// Rien n'est supposé en silence : voie inconnue = saisie libre ; type non pris
// en charge = montré, avec la raison ; textes, ordre des modules ou état du
// tableau non sûrs = dits avant le choix ; gare cliquée mais pas choisie =
// question avant de quitter la page (`quitter`) ou de connecter (`trancher`).

import { deroulante, h, icone, option, type Icone } from "../dom";
import { rendre, t, traduireMessage, type Cle, type Texte } from "../i18n";
import type { Mesureur } from "../palettes/ajuster";
import { PREF_MOTS_VOIE } from "../cles_panneau";
import { normaliser } from "../palettes/filtre";
import { rapport } from "../palettes/rendu";
import { Panneau, panneau } from "../panneau";
import { definition } from "../preferences";
import type { ChoixPanneau, EtatPanneau, ImportCatalogue, ListePanneaux, PanneauVue, ResumePanneau } from "../types";
import { ApercuTableau } from "./apercu";
import { demander, type Reponse } from "./dialogue";
import { griser, info, retraduireInfos, type SourceInfo } from "./infobulle";

export interface ContexteChoix {
  mesureur: Mesureur;
  lister(): Promise<ListePanneaux>;
  apercu(choix: ChoixPanneau): Promise<PanneauVue>;
  importer(dossier: boolean): Promise<ImportCatalogue | null>;
  choisir(choix: ChoixPanneau): Promise<void>;
  /** Mot de la plaque de voie d'une gare, "" : aucun ; null : l'automatique.
   *  Un réglage du dessin : gardé tout de suite, même connecté. */
  choisirMot(gare: string, mot: string | null): void;
  connecte(): boolean;
  occupe(): boolean;
  /** Adresse du contrôleur, « 020 » : elle ne suit pas le tableau. */
  adresse(): string;
  /** Dossier des tableaux importés. */
  dossier: string;
  messageErreur(e: unknown): Texte;
}

/** Descriptions des deux réponses qui continuent : ce qui suit la question. */
export interface InfosReponses {
  choisir: SourceInfo;
  garder: SourceInfo;
}

const ETATS: Readonly<Record<EtatPanneau, Cle>> = {
  essaye: "panneau.etat.essaye",
  controle_sur_document: "panneau.etat.controle",
  non_controle: "panneau.etat.non_controle",
};
/** Raisons d'import montrées d'un coup ; au-delà, leur nombre. */
const REFUS_MONTRES = 5;
/** Valeur de « Autre voie… » (impossible comme numéro de voie). */
const AUTRE = " ";
/** Valeur de « Automatique » dans la liste des mots (aucun mot ne s'écrit ainsi). */
const MOT_AUTO = " ";
/** Mots proposés pour la plaque de voie ; "" : aucun. */
const MOTS = (definition(PREF_MOTS_VOIE)?.valeurs ?? []) as string[];

/** « la chaux de fonds » trouve « La Chaux-de-Fonds ». */
const chercher = (texte: string): string => normaliser(texte.replace(/[-/.()']/g, " "));

/** Voies dans l'ordre des quais : 2 avant 10, puis les lettres. */
const parVoie = (a: string, b: string): number => a.localeCompare(b, undefined, { numeric: true });

const libelleType = (p: ResumePanneau): string => [p.type, p.variante, p.lieu].filter((x) => !!x).join(" · ");

let instances = 0;

export class ChoixTableau {
  readonly element: HTMLDivElement;
  readonly btChoisir: HTMLButtonElement;
  readonly recherche: HTMLInputElement;
  private readonly id = `choix-tableau-${++instances}`;
  private readonly actuel = h("p", { class: "tableau-actuel" });
  private readonly nombre = h("span", { class: "legende secondaire", role: "status" });
  private readonly boite: HTMLDivElement;
  /** Voie, type, dessin et remarques : refaits à chaque choix. Le bouton est à
   *  part, jamais recréé : quitter le champ de la voie en cliquant dessus ne
   *  perd pas le clic. */
  private readonly details = h("div", { class: "colonne" });
  private readonly ligneChoisir: HTMLDivElement;
  private readonly apercu: ApercuTableau;
  private readonly rappel = h("p", { class: "legende secondaire" });
  private readonly btDossier: HTMLButtonElement;
  private readonly btFichiers: HTMLButtonElement;
  private readonly aideImport = h("p", { class: "legende secondaire" });
  private readonly bilan = h("div", { class: "colonne serree", role: "status" });
  private readonly resultat = h("div", { role: "status" });

  private gares = new Map<string, ResumePanneau[]>();
  private visibles: string[] = [];
  private lignes: HTMLDivElement[] = [];
  private gare: string | null = null;
  /** Voie choisie dans la liste, ou AUTRE : numéro écrit à la main. */
  private voie: string = AUTRE;
  private voieLibre = "";
  private choisi: string | null = null;
  /** Vue dessinée, et raison si elle n'a pas pu l'être. */
  private vue: PanneauVue | null = null;
  /** Liste des mots de la plaque, si le tableau dessiné en a une. */
  private listeMots: HTMLSelectElement | null = null;
  private echec: Texte | null = null;
  private jeton = 0;
  private occupation = false;
  /** L'utilisateur a changé la gare, la voie ou le type : ouvrir la page n'est
   *  pas un choix. Faux de nouveau une fois le tableau choisi, ou gardé. */
  private modifie = false;
  private enCours: Promise<void> | null = null;
  private enQuestion = false;
  private erreurs: Texte[] = [];
  private dernierImport: ImportCatalogue | null = null;
  private erreurImport: Texte | null = null;
  private dernierChoix: { niveau: "succes" | "erreur"; texte: Texte | null } | null = null;
  /** Importés depuis l'ouverture : le tableau actuel peut se reprendre. */
  private readonly reimportes = new Set<string>();

  constructor(private readonly c: ContexteChoix) {
    this.recherche = h("input", {
      class: "champ",
      type: "search",
      id: `${this.id}-recherche`,
      spellcheck: false,
      autocomplete: "off",
      role: "combobox",
      "aria-expanded": "true",
      "aria-controls": `${this.id}-gares`,
      oninput: () => this.filtrer(),
      onkeydown: (e: KeyboardEvent) => this.touche(e),
    });
    this.boite = h("div", { class: "liste-gares", role: "listbox", id: `${this.id}-gares`, tabIndex: -1 });
    this.apercu = new ApercuTableau(c.mesureur);
    this.apercu.element.classList.add("toile-choix");
    this.btChoisir = info(h("button", { type: "button", class: "bouton accent", onclick: () => void this.valider() }), "info.panneau.choisir");
    this.btDossier = info(h("button", { type: "button", class: "bouton", onclick: () => void this.importer(true) }), "info.panneau.importer");
    this.btFichiers = info(h("button", { type: "button", class: "bouton", onclick: () => void this.importer(false) }), "info.panneau.importer_fichiers");
    this.ligneChoisir = h("div", { class: "ligne" }, this.btChoisir);
    this.element = h(
      "div",
      { class: "choix-tableau" },
      this.actuel,
      h("div", { class: "corps-choix" }, h("div", { class: "colonne serree colonne-gares" }, this.recherche, this.boite, this.nombre), h("div", { class: "colonne details-tableau" }, this.details, this.ligneChoisir, this.resultat, this.rappel)),
      h("div", { class: "colonne serree separe" }, h("div", { class: "ligne" }, this.btDossier, this.btFichiers), this.aideImport, this.bilan),
    );
    this.traduire();
  }

  /** Relit la liste (dossier des imports compris) et montre le tableau actuel. */
  async ouvrir(): Promise<void> {
    try {
      const l = await this.c.lister();
      this.erreurs = l.erreurs;
      this.gares = new Map();
      for (const p of l.panneaux) this.gares.set(p.gare, [...(this.gares.get(p.gare) ?? []), p]);
    } catch (e) {
      this.erreurs = [this.c.messageErreur(e)];
    }
    // sélection de l'utilisateur : gardée ; sinon, le tableau actuel, même
    // choisi ailleurs entre-temps
    const la = this.gare !== null && this.gares.has(this.gare);
    if (!la || !(this.modifie || this.estActuel())) this.reprendreActuel();
    this.filtrer();
    this.majBilan();
    await this.montrer();
  }

  traduire(): void {
    this.recherche.placeholder = t("panneau.rechercher");
    this.recherche.setAttribute("aria-label", t("panneau.rechercher"));
    this.boite.setAttribute("aria-label", t("panneau.gare"));
    this.btChoisir.textContent = t("panneau.choisir");
    this.btDossier.replaceChildren(icone("folder_add"), h("span", {}, t("panneau.importer")));
    this.btFichiers.replaceChildren(icone("arrow_upload"), h("span", {}, t("panneau.importer_fichiers")));
    this.aideImport.textContent = t("panneau.importer_aide", { chemin: this.c.dossier });
    if (this.gares.size) this.filtrer();
    this.majBilan();
    this.rendreDetails();
    retraduireInfos(this.element);
  }

  /** Connexion, opération en cours, tableau changé, adresse changée. */
  etatChange(): void {
    const p = panneau();
    this.actuel.replaceChildren(icone("location"), h("span", {}, p.vue.bloque ? traduireMessage(p.vue.bloque) : t("panneau.actuel", { panneau: `${p.nom()} · ${p.vue.type}` })));
    this.actuel.toggleAttribute("data-bloque", p.vue.bloque !== null);
    this.rappel.textContent = t("panneau.adresse_rappel", { adresse: this.c.adresse() });
    griser(this.btChoisir, this.impossible());
    const occupe: SourceInfo | null = this.occupation || this.c.occupe() ? "etat.occupe" : null;
    griser(this.btDossier, occupe);
    griser(this.btFichiers, occupe);
  }

  /** Mot de la plaque changé, ici ou ailleurs (annulé, réinitialisé). */
  motChange(): void {
    if (!this.vue || !this.listeMots) return;
    this.listeMots.value = this.motListe(this.vue);
    this.apercu.dessiner();
  }

  // ---------------------------------------------------------------- sélection
  private get panneaux(): ResumePanneau[] {
    return this.gare === null ? [] : (this.gares.get(this.gare) ?? []);
  }

  private voies(): string[] {
    return [...new Set(this.panneaux.flatMap((p) => p.voies ?? []))].sort(parVoie);
  }

  /** Tableaux possibles pour la voie choisie. */
  private candidats(): ResumePanneau[] {
    return this.panneaux.filter((p) => (this.voie === AUTRE ? p.voies === null : (p.voies ?? []).includes(this.voie)));
  }

  private resume(): ResumePanneau | null {
    return this.candidats().find((p) => p.id === this.choisi) ?? null;
  }

  private choix(): ChoixPanneau | null {
    const r = this.resume();
    if (!r) return null;
    return { id: r.id, gare: r.gare, voie: this.voieChoisie(), type: r.type, textes: r.textes };
  }

  /** Voie de la sélection ; null : aucune, ou inconnue. */
  private voieChoisie(): string | null {
    return (this.voie === AUTRE ? this.voieLibre.trim() : this.voie) || null;
  }

  private estActuel(): boolean {
    const a = panneau().vue;
    return !a.bloque && a.id === this.resume()?.id && a.voie === this.voieChoisie();
  }

  /** Montre le tableau actuel ; introuvable, il n'est jamais remplacé par un
   *  autre en silence. */
  private reprendreActuel(): void {
    const { vue } = panneau();
    this.modifie = false;
    this.gare = null;
    if (!vue.bloque && this.gares.has(vue.gare)) this.prendreGare(vue.gare, vue.voie);
  }

  private prendreGare(gare: string, voie: string | null = null): void {
    this.gare = gare;
    const connues = this.voies();
    this.voie = voie !== null && connues.includes(voie) ? voie : (voie === null ? connues[0] : undefined) ?? AUTRE;
    this.voieLibre = this.voie === AUTRE && voie !== null ? voie : "";
    this.dernierChoix = null;
    this.prendreType();
  }

  /** Le tableau actuel, sinon le premier qui se choisit. */
  private prendreType(): void {
    const l = this.candidats();
    const actuel = panneau().vue;
    this.choisi = (l.find((p) => p.id === actuel.id && !actuel.bloque) ?? l.find((p) => !p.refus) ?? l[0])?.id ?? null;
  }

  /** Pourquoi « Choisir ce tableau » est grisé (null : possible). */
  private impossible(): SourceInfo | null {
    if (this.occupation || this.c.occupe()) return "etat.occupe";
    const r = this.resume();
    if (!r) return "panneau.choisir_gare";
    const refus = r.refus;
    if (refus) return () => traduireMessage(refus);
    const echec = this.echec;
    if (echec) return () => rendre(echec);
    if (!this.vue) return "etat.occupe";
    const a = panneau().vue;
    if (!a.bloque && a.id === r.id && a.voie === this.vue.voie && !this.reimportes.has(r.id)) return "panneau.deja";
    return this.c.connecte() ? "panneau.deconnecter_dabord" : null;
  }

  // ---------------------------------------------------------------- liste des gares
  private filtrer(): void {
    const mots = chercher(this.recherche.value).split(" ").filter((x) => x !== "");
    this.visibles = [...this.gares.keys()].filter((g) => mots.every((x) => chercher(g).includes(x))).sort((a, b) => a.localeCompare(b, "fr"));
    // la mention distingue les gares ; catalogue entier importé, elle ne dit plus rien
    const connus = (g: string) => (this.gares.get(g) ?? []).some((p) => p.textes);
    const mention = [...this.gares.keys()].some((g) => !connus(g));
    this.lignes = this.visibles.map((g, i) => {
      return h(
        "div",
        { class: "option-gare", role: "option", id: `${this.id}-gare-${i}`, "aria-selected": "false", onclick: () => this.aller(i) },
        h("span", { class: "nom-gare" }, g),
        mention && connus(g) ? h("span", { class: "legende secondaire" }, t("panneau.textes_connus")) : null,
      );
    });
    this.boite.replaceChildren(...(this.lignes.length ? this.lignes : [h("div", { class: "liste-vide" }, t("panneau.aucune_gare"))]));
    this.nombre.textContent = t("panneau.gares_trouvees", { n: this.visibles.length });
    this.marquer();
  }

  /** Ligne de la gare choisie : marquée, visible, annoncée. */
  private marquer(): void {
    const i = this.gare === null ? -1 : this.visibles.indexOf(this.gare);
    this.lignes.forEach((l, j) => l.setAttribute("aria-selected", String(i === j)));
    if (i < 0) this.recherche.removeAttribute("aria-activedescendant");
    else {
      this.recherche.setAttribute("aria-activedescendant", `${this.id}-gare-${i}`);
      const l = this.lignes[i];
      // sans défiler la page autour de la liste
      if (l && this.boite.clientHeight) {
        // hors de vue : au milieu, visible même si le bas de la liste est coupé
        const milieu = l.offsetTop - (this.boite.clientHeight - l.offsetHeight) / 2;
        if (l.offsetTop < this.boite.scrollTop || l.offsetTop + l.offsetHeight > this.boite.scrollTop + this.boite.clientHeight) this.boite.scrollTop = milieu;
      }
    }
  }

  private aller(i: number): void {
    const g = this.visibles[Math.max(0, Math.min(this.visibles.length - 1, i))];
    if (g === undefined || g === this.gare) return;
    this.modifie = true;
    const a = panneau().vue;
    // revenir à la gare actuelle, c'est revenir à sa voie
    this.prendreGare(g, !a.bloque && a.gare === g ? a.voie : null);
    this.marquer();
    void this.montrer();
  }

  private touche(e: KeyboardEvent): void {
    const i = this.gare === null ? -1 : this.visibles.indexOf(this.gare);
    const pas: Record<string, number> = { ArrowDown: 1, ArrowUp: -1, PageDown: 6, PageUp: -6 };
    const d = pas[e.key];
    if (d !== undefined) {
      e.preventDefault();
      this.aller(i < 0 ? 0 : i + d);
    } else if (e.key === "Enter") {
      e.preventDefault();
      if (i < 0) this.aller(0);
    }
  }

  // ---------------------------------------------------------------- tableau
  /** Demande le dessin du tableau choisi, puis montre ses détails. */
  private async montrer(): Promise<void> {
    const jeton = ++this.jeton;
    this.vue = null;
    this.echec = null;
    const c = this.choix();
    if (c && !this.resume()?.refus) {
      try {
        const vue = await this.c.apercu(c);
        if (jeton !== this.jeton) return;
        this.vue = vue;
      } catch (e) {
        if (jeton !== this.jeton) return;
        this.echec = this.c.messageErreur(e);
      }
    }
    this.rendreDetails();
  }

  private rendreDetails(): void {
    const r = this.resume();
    this.ligneChoisir.hidden = this.gare === null || !r;
    this.rappel.hidden = !this.vue;
    this.listeMots = null;
    if (this.gare === null || !r) {
      this.details.replaceChildren(h("p", { class: "secondaire choix-vide" }, t("panneau.choisir_gare")));
      this.majResultat();
      this.etatChange();
      return;
    }
    const enfants: (HTMLElement | null)[] = [h("h3", {}, this.gare), this.champsVoie(), this.champType()];
    if (this.vue) {
      const p = new Panneau(this.vue);
      this.apercu.tableau = p;
      this.apercu.element.style.setProperty("--forme", rapport(p).toFixed(4));
      this.apercu.decrire(t("panneau.apercu", { panneau: rendre(this.vue.nom), type_panneau: this.vue.type }));
      enfants.push(this.apercu.element);
    }
    enfants.push(this.faits(r));
    this.details.replaceChildren(...enfants.filter((x): x is HTMLElement => x !== null));
    if (this.vue) this.apercu.mettreAJour(this.vue.modules.map((x) => x.neutre));
    this.majResultat();
    this.etatChange();
  }

  private champsVoie(): HTMLElement {
    const connues = this.voies();
    const inconnues = this.panneaux.some((p) => p.voies === null);
    const id = `${this.id}-voie`;
    const saisie = () => {
      const champ = h("input", { class: "champ court", type: "text", id: connues.length ? `${id}-libre` : id, maxlength: 10, spellcheck: false, autocomplete: "off", "aria-label": t("panneau.voie_libre"), "aria-describedby": `${id}-aide` });
      champ.value = this.voieLibre;
      champ.addEventListener("input", () => {
        this.modifie = true;
        this.voieLibre = champ.value;
        this.etatChange();
      });
      // à la fin de la saisie : le dessin (plaque de voie) suit
      champ.addEventListener("change", () => void this.montrerApres(champ));
      return champ;
    };
    const controles: HTMLElement[] = [];
    if (connues.length) {
      const liste = h("select", { class: "champ", id }, ...connues.map((v) => option(v)), ...(inconnues ? [option(AUTRE, t("panneau.autre_voie"))] : []));
      liste.value = this.voie;
      liste.addEventListener("change", () => {
        this.modifie = true;
        this.voie = liste.value;
        this.prendreType();
        void this.montrer().then(() => this.details.querySelector<HTMLElement>(`#${id}`)?.focus());
      });
      controles.push(deroulante(liste));
    }
    const libre = this.voie === AUTRE;
    if (libre) controles.push(saisie());
    return h(
      "div",
      { class: "colonne serree" },
      // fenêtre étroite ou grand texte : le mot passe entier à la ligne suivante
      h("div", { class: "ligne" }, h("div", { class: "ligne serree" }, h("label", { for: id }, t("panneau.voie")), ...controles), this.champMot()),
      libre ? h("p", { class: "legende secondaire", id: `${id}-aide` }, t("panneau.voie_aide")) : null,
    );
  }

  /** Mot de la plaque : celui de la gare, ou un autre. Le même mot ne se propose
   *  pas deux fois. */
  private champMot(): HTMLElement | null {
    const v = this.vue;
    if (!v || v.sans_plaque) return null;
    const id = `${this.id}-mot`;
    const auto = v.mot_voie ? t("panneau.mot_auto", { mot: v.mot_voie }) : t("panneau.mot_auto_aucun");
    const liste = h("select", { class: "champ", id }, option(MOT_AUTO, auto), ...MOTS.filter((x) => x !== (v.mot_voie ?? "")).map((x) => option(x, x || t("panneau.mot_aucun"))));
    liste.value = this.motListe(v);
    liste.addEventListener("change", () => {
      this.c.choisirMot(v.gare, liste.value === MOT_AUTO ? null : liste.value);
      this.motChange();
    });
    this.listeMots = info(liste, "info.panneau.mot");
    return h("div", { class: "ligne" }, h("label", { for: id }, t("panneau.mot")), deroulante(liste));
  }

  /** Ligne de la liste des mots pour ce tableau. */
  private motListe(v: PanneauVue): string {
    const mot = new Panneau(v).motChoisi;
    return mot === null || mot === (v.mot_voie ?? "") ? MOT_AUTO : mot;
  }

  /** Dessin refait après la saisie de la voie : le champ garde le focus s'il
   *  l'avait ; un clic sur « Choisir ce tableau » n'est pas perdu (le bouton
   *  n'est pas recréé, et `valider` attend l'aperçu). */
  private async montrerApres(champ: HTMLInputElement): Promise<void> {
    const focus = document.activeElement === champ;
    await this.montrer();
    if (focus) this.details.querySelector<HTMLElement>(`#${champ.id}`)?.focus();
  }

  private champType(): HTMLElement | null {
    const l = this.candidats();
    const nom = `${this.id}-type`;
    if (l.length < 2) {
      const p = l[0];
      return p ? h("p", { class: "ligne" }, h("span", { class: "secondaire" }, t("panneau.type")), h("span", { class: "fort" }, libelleType(p))) : null;
    }
    return h(
      "div",
      { class: "colonne serree", role: "radiogroup", "aria-label": t("panneau.type") },
      h("p", {}, t("panneau.deux_types")),
      ...l.map((p, i) => {
        const r = h("input", { type: "radio", name: nom, id: `${nom}-${i}`, value: p.id });
        r.checked = p.id === this.choisi;
        r.disabled = p.refus !== null;
        r.addEventListener("change", () => {
          this.modifie = true;
          this.choisi = p.id;
          void this.montrer().then(() => this.details.querySelector<HTMLElement>(`#${nom}-${i}`)?.focus());
        });
        return h(
          "label",
          { class: "case haut", for: r.id },
          r,
          h("span", { class: "colonne serree" }, h("span", {}, libelleType(p)), p.refus ? h("span", { class: "legende secondaire" }, traduireMessage(p.refus)) : null),
        );
      }),
    );
  }

  /** Ce qu'il faut savoir avant de choisir : état, textes, ordre supposé. */
  private faits(r: ResumePanneau): HTMLElement {
    const note = (ic: Icone, texte: string, niveau = "") => h("p", { class: "note-suivi", "data-niveau": niveau || undefined }, icone(ic, undefined, true), h("span", {}, texte));
    const v = this.vue;
    const notes: HTMLElement[] = [];
    if (r.refus) notes.push(note("warning", traduireMessage(r.refus), "alerte"));
    if (this.echec) notes.push(note("error_circle", rendre(this.echec), "erreur"));
    if (v) {
      const etat = [t("panneau.modules", { n: v.modules.length }), t(ETATS[v.etat]), ...(v.textes ? [t("panneau.textes_connus")] : [])];
      notes.push(note(v.etat === "essaye" ? "checkmark_circle" : "info", etat.join(" · "), v.etat === "essaye" ? "succes" : ""));
      if (!v.textes) notes.push(note("info", t("panneau.sans_textes")));
      if (!v.ordre_prouve) notes.push(note("warning", t("panneau.ordre.message", { type_panneau: v.type }), "alerte"));
    }
    if (r.remarque) {
      const n = note("info", t("panneau.remarque", { texte: r.remarque }));
      notes.push(n);
    }
    return h("div", { class: "colonne serree" }, ...notes);
  }

  /** « Choisir ce tableau » ; un deuxième appel attend le premier. */
  valider(): Promise<void> {
    return (this.enCours ??= this.enregistrer().finally(() => (this.enCours = null)));
  }

  private async enregistrer(): Promise<void> {
    if (!this.vue && !this.echec) await this.montrer(); // voie qui vient d'être écrite
    const c = this.choix();
    if (!c || this.impossible()) return this.etatChange();
    this.occupation = true;
    this.etatChange();
    try {
      await this.c.choisir(c);
      this.reimportes.delete(c.id);
      this.modifie = false;
      this.dernierChoix = { niveau: "succes", texte: null };
    } catch (e) {
      this.dernierChoix = { niveau: "erreur", texte: this.c.messageErreur(e) };
    } finally {
      this.occupation = false;
    }
    this.majResultat();
    this.majBilan();
    this.etatChange();
  }

  // ---------------------------------------------------------------- sélection en attente
  /** Une sélection de l'utilisateur n'est pas (encore) le tableau actuel. */
  enAttente(): boolean {
    return this.modifie && !this.estActuel();
  }

  /** Quitter la page ou connecter attend une réponse : une sélection à
   *  trancher, ou un choix qui s'enregistre encore. */
  aTrancher(): boolean {
    return this.enCours !== null || this.enAttente();
  }

  /** Avant de quitter la page (assistant, Paramètres) : `suite` tout de suite
   *  s'il n'y a rien en attente, sinon selon la réponse. */
  quitter(suite: () => void): void {
    if (!this.aTrancher()) return suite();
    void this.trancher().then((oui) => {
      if (oui) suite();
    });
  }

  /** Demande que faire de la sélection ; vrai : continuer. Faux : l'utilisateur
   *  reste, le choix a échoué, ou la question est déjà posée. Une gare cliquée
   *  sans être choisie laisserait l'ancien tableau, et ses écritures permises,
   *  sans un mot. */
  async trancher(infos: InfosReponses = { choisir: "info.panneau.choisir", garder: "info.panneau.garder" }): Promise<boolean> {
    if (this.enQuestion) return false;
    this.enQuestion = true;
    try {
      return await this.demanderChoix(infos);
    } finally {
      this.enQuestion = false;
    }
  }

  private async demanderChoix(infos: InfosReponses): Promise<boolean> {
    // « Choisir ce tableau » vient d'être cliqué : sa réponse décide
    if (this.enCours) {
      await this.enCours;
      return !this.enAttente();
    }
    await this.montrer(); // voie écrite sans quitter le champ
    const r = this.resume();
    const raison = this.impossible();
    const a = panneau().vue;
    let nom = this.vue ? rendre(this.vue.nom) : this.nomSelection();
    let actuel = panneau().nom();
    // même gare et même voie : le type les distingue
    if (r && !a.bloque && nom === actuel) [nom, actuel] = [`${nom} · ${libelleType(r)}`, `${actuel} · ${libelleType(a)}`];
    const garder: Reponse = a.bloque
      ? { libelle: t("panneau.quitter.sans_choisir"), info: "info.panneau.sans_choisir" }
      : { libelle: t("panneau.quitter.garder", { panneau: actuel }), info: infos.garder };
    const reponse = await demander({
      titre: t(raison ? "panneau.quitter.impossible" : "panneau.quitter.titre", { panneau: nom }),
      message: [
        raison ? (typeof raison === "function" ? raison() : t(raison)) : t("panneau.quitter.message"),
        a.bloque ? traduireMessage(a.bloque) : t(raison ? "panneau.quitter.reste" : "panneau.actuel", { panneau: actuel }),
      ].join("\n\n"),
      reponses: [
        raison ? { libelle: t("panneau.quitter.revenir"), info: "info.panneau.revenir", accent: true } : { libelle: t("panneau.choisir"), info: infos.choisir, accent: true },
        garder,
      ],
      focus: 0,
    });
    if (reponse === 1) {
      this.recherche.value = ""; // sinon la gare actuelle peut manquer à la liste
      this.reprendreActuel();
      this.filtrer();
      await this.montrer();
      return true;
    }
    if (reponse === 0 && !raison) {
      await this.valider();
      if (!this.enAttente()) return true;
      this.resultat.scrollIntoView({ block: "nearest" });
    }
    // le dessin a été refait : le focus revient au bouton, ou à la recherche
    (this.btChoisir.disabled ? this.recherche : this.btChoisir).focus();
    return false;
  }

  private nomSelection(): string {
    const gare = this.gare ?? "";
    const voie = this.voieChoisie();
    return voie === null ? gare : t("panneau.nom", { gare, voie });
  }

  private majResultat(): void {
    const d = this.dernierChoix;
    if (!d) return this.resultat.replaceChildren();
    const texte = d.texte ? rendre(d.texte) : t("panneau.choisi", { panneau: panneau().nom() });
    this.resultat.replaceChildren(h("div", { class: "message", "data-niveau": d.niveau }, icone(d.niveau === "succes" ? "checkmark_circle" : "error_circle"), h("span", { class: "texte" }, texte)));
  }

  // ---------------------------------------------------------------- import
  private async importer(dossier: boolean): Promise<void> {
    this.occupation = true;
    this.etatChange();
    try {
      const r = await this.c.importer(dossier);
      if (r) {
        this.dernierImport = r;
        this.erreurImport = null;
        for (const id of r.importes) this.reimportes.add(id);
      }
    } catch (e) {
      this.dernierImport = null;
      this.erreurImport = this.c.messageErreur(e);
    } finally {
      this.occupation = false;
    }
    await this.ouvrir();
  }

  private majBilan(): void {
    const blocs: HTMLElement[] = [];
    const bloc = (niveau: string, ic: Icone, titre: string, detail: Texte[] = []) => {
      const reste = detail.length - REFUS_MONTRES;
      const liste = detail.length ? h("ul", {}, ...detail.slice(0, REFUS_MONTRES).map((x) => h("li", {}, rendre(x))), ...(reste > 0 ? [h("li", {}, t("panneau.et_autres", { n: reste }))] : [])) : null;
      blocs.push(h("div", { class: "message", "data-niveau": niveau }, icone(ic), h("div", { class: "texte selectionnable" }, h("p", {}, titre), liste)));
    };
    const r = this.dernierImport;
    if (this.erreurImport) bloc("erreur", "error_circle", rendre(this.erreurImport));
    if (r?.importes.length) bloc("succes", "checkmark_circle", t("panneau.importes", { n: r.importes.length }));
    // le Rust garde l'ancien contenu jusqu'à un nouveau choix
    if (this.reimportes.has(panneau().vue.id)) bloc("alerte", "warning", t("panneau.reimporte"));
    if (r?.refuses.length) bloc("alerte", "warning", t("panneau.refuses", { n: r.refuses.length }), r.refuses);
    if (this.erreurs.length) bloc("alerte", "warning", t("panneau.fichiers_refuses", { n: this.erreurs.length }), this.erreurs);
    this.bilan.replaceChildren(...blocs);
  }
}
