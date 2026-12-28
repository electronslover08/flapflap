// Vue « Programmation des modules » : assistant en 5 étapes qui suit les
// fenêtres 00 à 05 de Palinc_Test (rappelées en sous-titre ; la 02, retrait
// du cavalier de test, ne s'ouvre que si la case est cochée ;
// textes réécrits, décision C11), avec à droite la liste des modules et un essai
// de position. L'état de l'assistant et les séquences série sont côté Rust
// (palinc.rs) ; ici : affichage, champs saisis et leurs liens (la case 6 suit
// l'adresse, limites, couleurs). Les numéros des étapes (« 4. », « 6. ») sont
// gardés : les messages de l'assistant y renvoient.

import { deroulante, h, icone } from "../dom";
import { griser, info, redecrire, type SourceInfo } from "../composants/infobulle";
import { champNombre, type ChampNombre } from "../composants/nombre";
import { rendre, t, traduireMessage, traduireParam, type Cle as CleTexte, type MessageCle, type ParamMessage } from "../i18n";
import { panneau } from "../panneau";
import { tables } from "../tables";
import type { ActionPalinc, Assistant, Champs, Cible, LigneModule, Maj, ModuleVue, ResultatModules, ValeursProtocole } from "../types";

const P = tables.palinc;

export type CheminModules = Exclude<Cible, "tableau">;

export interface ActionsModules {
  /** Autre liaison choisie à l'étape 00. */
  cheminChange: () => void;
  palinc: (action: ActionPalinc) => void;
  demarrer: () => void;
  chercher: () => void;
  ouvrirDossier: () => void;
}

type Page = 0 | 1 | 2 | 3 | 4 | 5;
/** Ce que fait « Suivant », étape par étape. */
const SUIVANT: Readonly<Record<number, CleTexte>> = { 1: "info.palinc.suivant_1", 2: "info.palinc.suivant_2", 3: "info.palinc.suivant_3", 4: "info.palinc.suivant_4" };
const RANG: Record<Page, number> = { 0: 1, 1: 2, 2: 2, 3: 3, 4: 4, 5: 5 };

/** Au-delà, un « grand » module (case 3 de Palinc_Test), en mm. */
const GRAND_MM = 180;

/** Lectures de Palinc_Test permises à l'unité (vérifiées aussi par le Rust). */
const LECTURES = ["90", "91", "94", "99", "9A", "9B", "9C", "9D", "9E", "9F"] as const;

function saisie(id: string, classe: string, props: Record<string, unknown> = {}): HTMLInputElement {
  return h("input", { class: `champ ${classe}`, id, type: "text", spellcheck: false, ...props });
}

export class VueModules {
  readonly element: HTMLElement;
  assistant: Assistant = { page: 0, calib_demarree: false, calib_validee: false, pulses1: 0, pulses2: 0, message: null };

  // étape 00
  readonly port = h("span", { class: "selectionnable corps-fort" });
  readonly chemins: Record<CheminModules, HTMLInputElement> = {
    modules_cotapi: h("input", { type: "radio", name: "mod-chemin", id: "mod-chemin-cotapi", value: "modules_cotapi", checked: true }),
    modules: h("input", { type: "radio", name: "mod-chemin", id: "mod-chemin-direct", value: "modules" }),
  };
  private readonly avantCotapi: HTMLElement;
  private readonly avantDirect: HTMLElement;
  /** « Brancher la palette… » : seulement en direct, tout reste monté sinon. */
  private readonly brancher: HTMLElement;
  private readonly controleur = h("span", { class: "secondaire legende" });
  private adresseControleur = "020";
  // étape 01
  readonly adresse = saisie("mod-adresse", "court centre", { value: "0", inputMode: "numeric" });
  readonly grand = h("input", { type: "checkbox", id: "mod-grand", checked: true });
  readonly radiosPositions: HTMLInputElement[];
  readonly typeCode = h("span", { class: "secondaire" });
  readonly serie = saisie("mod-serie", "moyen", { readOnly: true });
  /** Par le contrôleur seulement : cavalier « Jumper Test » posé. */
  readonly cavalier = h("input", { type: "checkbox", id: "mod-cavalier" });
  private readonly ligneCavalier: HTMLElement;
  readonly nouvelleAdresse = saisie("mod-nouvelle", "court", { value: "0", inputMode: "numeric" });
  readonly iRepos = saisie("mod-i-repos", "court", { value: P.courant_repos });
  readonly btChercher: HTMLButtonElement;
  readonly progression = h("span", { class: "secondaire legende", "aria-live": "polite" });
  readonly btLire: HTMLButtonElement;
  readonly btStep: HTMLButtonElement;
  // étape 03
  readonly limiteRot = h("span", { class: "secondaire" });
  readonly btTourner: HTMLButtonElement;
  readonly iRot = saisie("mod-i-rot", "court", { value: P.courant_rotation.grand });
  readonly btStep3: HTMLButtonElement;
  readonly suite3: HTMLElement[];
  // étape 04
  readonly btPulse1: HTMLButtonElement;
  readonly pulses1 = h("span", { class: "compteur" }, "0");
  readonly posCalib = saisie("mod-pos-calib", "court", { value: "0", inputMode: "numeric" });
  readonly texteCalib = h("span", { class: "secondaire" });
  readonly btPulse2: HTMLButtonElement;
  readonly pulses2 = h("span", { class: "compteur" }, "0");
  readonly limites = h("span", { class: "secondaire" });
  readonly etiquette = h("span", { class: "etiquette" }, "0");
  readonly suite4: HTMLElement[];
  // étape 05
  readonly protocole: Record<keyof ValeursProtocole, HTMLInputElement>;
  readonly remarque: HTMLSelectElement;
  readonly chemin = h("span", { class: "selectionnable" });
  // titre, message, navigation
  readonly titre = h("h2", { class: "sous-titre", id: "titre-palinc" });
  readonly sousTitre = h("span", { class: "secondaire legende" });
  readonly message = h("p", { class: "erreur message-palinc", role: "alert" });
  readonly pages: Record<Page, HTMLElement>;
  readonly navigation: Record<"precedent" | "suivant" | "redemarrer" | "demarrer" | "protocoler" | "nePasProtocoler", HTMLButtonElement>;
  // colonne de droite
  readonly champModule: HTMLSelectElement;
  /** Écritures bloquées : dit en clair, pas seulement au survol des boutons. */
  private readonly texteBloque = h("span", {});
  private readonly noteBloque = h("p", { class: "note-suivi", "data-niveau": "alerte", hidden: true }, icone("warning", undefined, true), this.texteBloque);
  readonly moduleSierre = h("span", { class: "secondaire legende info-module" });
  readonly corpsTable = h("tbody", {});
  readonly infoModule = h("p", { class: "mono selectionnable info-module" });
  /** Dernière lecture du module et types de la table, gardés en codes (langue). */
  private info: MessageCle | null = null;
  private readonly types = new Map<number, ParamMessage>();
  /** Par le contrôleur seulement : type et adresse prévus par le tableau. */
  readonly btReparer: HTMLButtonElement;
  private readonly reparation: HTMLElement;
  /** Autres fonctions de Palinc_Test, par le contrôleur seulement. */
  readonly autres: HTMLDetailsElement;
  readonly btSauvegarder: HTMLButtonElement;
  readonly btRestaurer: HTMLButtonElement;
  readonly btTester: HTMLButtonElement;
  readonly btTable: HTMLButtonElement;
  readonly btLireBrut: HTMLButtonElement;
  readonly paletteVisible: ChampNombre;
  readonly commande: HTMLSelectElement;
  readonly elementCalib: ChampNombre;
  private enRecherche = false;
  readonly posEssai: ChampNombre;
  readonly btAller: HTMLButtonElement;
  readonly btZero: HTMLButtonElement;
  readonly texteEssai = h("span", { class: "secondaire" });

  private readonly textes: { el: HTMLElement; cle: CleTexte; attribut?: string }[] = [];
  private readonly entetes: HTMLTableCellElement[] = [];

  constructor(a: ActionsModules) {
    const fixe = <E extends HTMLElement>(el: E, cle: CleTexte, attribut?: string): E => {
      this.textes.push(attribut ? { el, cle, attribut } : { el, cle });
      return el;
    };
    const texte = (cle: CleTexte, classe = "texte") => fixe(h("span", { class: classe }), cle);
    const libelleDe = (pour: string, cle: CleTexte) => fixe(h("label", { class: "texte", for: pour }), cle);
    const bouton = (cle: CleTexte, action: () => void, aide: SourceInfo, classe = "bouton") => info(fixe(h("button", { type: "button", class: classe, onclick: action }), cle), aide);
    const pal = (action: ActionPalinc) => () => a.palinc(action);
    const valeur = (...enfants: (Node | string)[]) => h("span", { class: "valeur ligne" }, ...enfants);

    // ------------------------------------------------------------ 00
    this.avantCotapi = texte("palinc.p00.avant_cotapi", "");
    this.avantDirect = texte("palinc.p00.avant", "");
    for (const r of Object.values(this.chemins)) r.addEventListener("change", () => { this.majChemin(); a.cheminChange(); });
    const choix = (r: HTMLInputElement, cle: CleTexte) => h("label", { class: "case", for: r.id }, r, fixe(h("span", {}), cle));
    const page00 = h(
      "div",
      { class: "colonne texte-long" },
      texte("palinc.p00.intro", ""),
      fixe(
        h(
          "div",
          { class: "colonne", role: "radiogroup" },
          choix(this.chemins.modules_cotapi, "palinc.p00.par_cotapi"),
          choix(this.chemins.modules, "palinc.p00.direct"),
        ),
        "palinc.p00.chemin",
        "aria-label",
      ),
      this.avantCotapi,
      this.avantDirect,
      h("p", { class: "ligne" }, texte("palinc.p00.port", ""), this.port, texte("palinc.p00.port_aide", "secondaire")),
      this.controleur,
    );

    // ------------------------------------------------------------ 01
    this.radiosPositions = P.nb_positions.map((n) =>
      h("input", { type: "radio", name: "mod-positions", value: n, id: `mod-pos-${n}`, checked: n === "62", onchange: () => this.majLimites() }),
    );
    this.btChercher = bouton("palinc.rechercher", a.chercher, () => t(this.enRecherche ? "info.arreter_recherche" : "info.palinc.rechercher"));
    this.btLire = h("button", { type: "button", class: "bouton", onclick: pal("lire") });
    fixe(info(this.btLire, "info.palinc.lire"), "palinc.lire");
    this.btStep = info(h("button", { type: "button", class: "bouton", onclick: pal("pas") }, "STEP"), "info.palinc.pas");
    this.brancher = texte("palinc.p01.e1", "seule");
    this.ligneCavalier = h("div", { class: "seule" }, h("label", { class: "case", for: this.cavalier.id }, this.cavalier, fixe(h("span", {}), "palinc.cavalier")));
    this.cavalier.addEventListener("change", () => this.majCavalier());
    const page01 = h(
      "div",
      { class: "etapes" },
      this.brancher,
      libelleDe("mod-adresse", "palinc.p01.e2"),
      valeur(this.adresse, this.btLire, this.btStep, this.btChercher, this.progression),
      this.ligneCavalier,
      libelleDe("mod-grand", "palinc.p01.e3"),
      valeur(h("span", { class: "case" }, this.grand)),
      texte("palinc.p01.e4"),
      valeur(h("span", { class: "radios" }, ...this.radiosPositions.map((r) => h("label", { class: "case", for: r.id }, r, r.value)), this.typeCode)),
      libelleDe("mod-serie", "palinc.p01.e5"),
      valeur(this.serie),
      libelleDe("mod-nouvelle", "palinc.p01.e6"),
      valeur(this.nouvelleAdresse),
      libelleDe("mod-i-repos", "palinc.p01.e7"),
      valeur(this.iRepos, texte("palinc.p01.e7_aide", "secondaire")),
    );

    // ------------------------------------------------------------ 02
    const page02 = h("div", { class: "etapes" }, texte("palinc.p02.e1", "seule"), texte("palinc.p02.e2", "seule"));

    // ------------------------------------------------------------ 03
    this.btTourner = bouton("palinc.tourner", pal("tourner"), "info.palinc.tourner");
    this.btStep3 = info(h("button", { type: "button", class: "bouton", onclick: pal("pas") }, "STEP"), "info.palinc.pas");
    const l3 = texte("palinc.p03.e3");
    const b3 = valeur(this.btStep3);
    const l4 = texte("palinc.p03.e4", "seule");
    this.suite3 = [l3, b3, l4];
    const page03 = h(
      "div",
      { class: "etapes" },
      libelleDe("mod-i-rot", "palinc.p03.e1"),
      valeur(this.btTourner, this.iRot, this.limiteRot),
      texte("palinc.p03.e2", "seule"),
      l3,
      b3,
      l4,
    );

    // ------------------------------------------------------------ 04
    this.btPulse1 = info(h("button", { type: "button", class: "bouton", onclick: pal("pulse1") }, "PULSE"), "info.palinc.pulse");
    this.btPulse2 = info(h("button", { type: "button", class: "bouton", onclick: pal("pulse2") }, "PULSE"), "info.palinc.pulse");
    this.etiquette.style.color = tables.couleurs.noir;
    this.etiquette.style.backgroundColor = tables.couleurs.jaune_etiquette;
    const s4 = [
      texte("palinc.p04.e4"),
      valeur(this.btPulse2, this.pulses2, this.limites),
      texte("palinc.p04.e5", "seule"),
      texte("palinc.p04.e6"),
      valeur(this.etiquette),
      texte("palinc.p04.e7", "seule ok"),
    ];
    this.suite4 = s4;
    const page04 = h(
      "div",
      { class: "etapes" },
      texte("palinc.p04.e1"),
      valeur(this.btPulse1, this.pulses1),
      libelleDe("mod-pos-calib", "palinc.p04.e2"),
      valeur(this.posCalib, this.texteCalib),
      texte("palinc.p04.e3", "seule"),
      ...s4,
    );

    // ------------------------------------------------------------ 05
    this.protocole = {} as Record<keyof ValeursProtocole, HTMLInputElement>;
    const page05 = h("div", { class: "etapes" }, texte("palinc.p05.intro", "seule"));
    for (const [cle] of P.champs_protocole) {
      const champ = saisie(`proto-${cle}`, "moyen");
      this.protocole[cle as keyof ValeursProtocole] = champ;
      page05.append(libelleDe(champ.id, `palinc.protocole.${cle}` as CleTexte), valeur(champ));
    }
    this.remarque = h("select", { class: "champ large", id: "proto-remarque" }, ...P.remarques_protocole.map((r) => h("option", { value: r }, r)));
    const dossier = bouton("palinc.ouvrir_dossier", a.ouvrirDossier, "info.ouvrir_dossier");
    dossier.prepend(icone("folder_open"));
    page05.append(
      libelleDe("proto-remarque", "palinc.protocole.remarque"),
      valeur(deroulante(this.remarque)),
      h("p", { class: "seule ligne" }, dossier, h("span", { class: "secondaire" }, texte("palinc.p05.fichier", ""), " ", this.chemin)),
    );

    this.pages = { 0: page00, 1: page01, 2: page02, 3: page03, 4: page04, 5: page05 };
    this.navigation = {
      redemarrer: bouton("palinc.redemarrer", pal("redemarrer"), () => t(this.assistant.page === 4 && this.assistant.calib_validee ? "info.palinc.redemarrer_fin" : "info.palinc.redemarrer"), "bouton gauche"),
      nePasProtocoler: bouton("palinc.ne_pas_protocoler", pal("ne_pas_protocoler"), "info.palinc.ne_pas_protocoler"),
      precedent: bouton("palinc.precedent", pal("precedent"), "info.palinc.precedent"),
      suivant: bouton("palinc.suivant", pal("suivant"), () => t(SUIVANT[this.assistant.page] ?? "info.palinc.suivant_1"), "bouton accent"),
      demarrer: bouton("palinc.demarrer", a.demarrer, "info.palinc.demarrer", "bouton accent"),
      protocoler: bouton("palinc.protocoler", pal("protocoler"), "info.palinc.protocoler", "bouton accent"),
    };

    const assistant = h(
      "section",
      { class: "assistant", "aria-labelledby": "titre-palinc" },
      h("div", { class: "assistant-titre" }, this.titre, this.sousTitre, this.noteBloque),
      ...Object.values(this.pages),
      this.message,
      h("div", { class: "navigation" }, ...Object.values(this.navigation)),
    );

    // ------------------------------------------------------------ colonne de droite
    this.champModule = h(
      "select",
      { class: "champ moyen", id: "mod-sierre", onchange: () => this.choisirModule() },
    );
    this.remplirModules();
    this.posEssai = champNombre({ mini: 0, maxi: 79, defaut: 0, id: "mod-pos-essai", auChangement: () => this.majTextes() });
    this.btAller = bouton("palinc.aller", pal("aller"), "info.palinc.aller");
    this.btZero = bouton("palinc.zero", pal("zero"), "info.palinc.zero");
    for (const cle of ["palinc.table.adresse", "palinc.table.type", "palinc.table.position"] as const) this.entetes.push(fixe(h("th", {}), cle));
    const table = h("table", { class: "table" }, h("thead", {}, h("tr", {}, ...this.entetes)), this.corpsTable);
    fixe(table, "palinc.trouves_nom", "aria-label");
    this.btReparer = bouton("palinc.reparer", pal("reparer"), "info.palinc.reparer");
    this.reparation = h("div", { class: "colonne reparation" }, this.btReparer, texte("palinc.reparer_aide", "secondaire legende"));
    this.btSauvegarder = bouton("palinc.sauvegarder", pal("sauvegarder"), "info.palinc.sauvegarder");
    this.btRestaurer = bouton("palinc.restaurer", pal("restaurer"), "info.palinc.restaurer");
    // pendant le test, le même bouton l'arrête (comme une recherche)
    this.btTester = info(h("button", { type: "button", class: "bouton", onclick: () => (this.enRecherche ? a.chercher() : a.palinc("tester")) }), () => t(this.enRecherche ? "info.palinc.tester_arreter" : "info.palinc.tester"));
    this.btTable = bouton("palinc.table_calculee", pal("table_calculee"), "info.palinc.table_calculee");
    this.btLireBrut = bouton("palinc.lecture_envoyer", pal("lire_brut"), "info.palinc.lecture");
    this.paletteVisible = champNombre({ mini: 0, maxi: 79, defaut: 0, id: "mod-palette-visible" });
    this.elementCalib = champNombre({ mini: 0, maxi: 79, defaut: 0, id: "mod-element" });
    this.elementCalib.element.hidden = true;
    this.commande = h(
      "select",
      { class: "champ", id: "mod-commande", onchange: () => { this.elementCalib.element.hidden = this.commande.value !== "9C"; } },
      ...LECTURES.map((c) => fixe(h("option", { value: c }), `palinc.r${c}`)),
    );
    this.autres = h(
      "details",
      { class: "details autres" },
      info(h("summary", {}, icone("chevron_right", undefined, true), fixe(h("span", {}), "palinc.autres")), "info.palinc.autres"),
      h(
        "div",
        { class: "etapes" },
        h("div", { class: "seule ligne" }, this.btSauvegarder, this.btRestaurer, this.btTester),
        libelleDe("mod-palette-visible", "palinc.palette_visible"),
        valeur(this.paletteVisible.element, this.btTable),
        libelleDe("mod-commande", "palinc.lecture"),
        valeur(deroulante(this.commande), this.elementCalib.element, this.btLireBrut),
      ),
    );
    const liste = h("div", { class: "liste-modules" }, table);
    // la liste raccourcit quand la place manque : la ligne choisie reste visible
    new ResizeObserver(() => {
      const tr = this.corpsTable.querySelector<HTMLTableRowElement>('tr[aria-selected="true"]');
      if (!tr) return;
      const bas = tr.offsetTop + tr.offsetHeight;
      if (bas > liste.scrollTop + liste.clientHeight) liste.scrollTop = bas - liste.clientHeight;
    }).observe(liste);
    const cote = h(
      "section",
      { class: "cote", "aria-labelledby": "titre-cote" },
      h("h2", { id: "titre-cote" }, fixe(h("label", { for: "mod-sierre" }), "palinc.module_sierre")),
      h("div", { class: "colonne choix-module" }, deroulante(this.champModule), this.moduleSierre),
      fixe(h("h2", {}), "palinc.trouves"),
      liste,
      this.infoModule,
      this.reparation,
      h("h2", {}, fixe(h("label", { for: "mod-pos-essai" }), "palinc.essai")),
      h("div", { class: "ligne" }, this.posEssai.element, this.btAller, this.btZero, this.texteEssai),
    );
    this.viderTable();

    this.element = h("div", { class: "vue", id: "vue-modules", hidden: true }, h("div", { class: "modules" }, h("div", { class: "gauche-modules" }, assistant, this.autres), cote));

    // liens entre champs (traces de fia_gui.py)
    this.adresse.addEventListener("input", () => {
      // la case 6 suit l'adresse actuelle : pas de renumérotation involontaire
      this.nouvelleAdresse.value = this.adresse.value;
      this.majLimites();
    });
    this.grand.addEventListener("change", () => {
      // la limite du courant en mouvement passe de < 110 à < 170 mA
      const valeurs = [P.courant_rotation.petit, P.courant_rotation.grand];
      if (valeurs.includes(this.iRot.value)) this.iRot.value = this.courantRotation();
      this.majLimites();
    });
    this.posCalib.addEventListener("input", () => this.majTextes());
    this.traduire();
    this.rendre(this.assistant);
  }

  /** Textes fixes (au démarrage et au changement de langue). */
  traduire(): void {
    for (const { el, cle, attribut } of this.textes) {
      if (attribut) el.setAttribute(attribut, t(cle));
      else el.textContent = t(cle);
    }
    this.btLire.setAttribute("aria-label", t("palinc.lire_nom"));
    for (const n of [this.posEssai, this.paletteVisible, this.elementCalib]) n.traduire();
    this.posEssai.input.setAttribute("aria-label", t("palinc.position"));
    this.elementCalib.input.setAttribute("aria-label", t("palinc.element"));
    this.btTester.textContent = t(this.enRecherche ? "commun.arreter" : "palinc.tester");
    this.nommerModules();
    this.choisirModule();
    this.viderTableSiVide();
    if (this.info) this.infoModule.textContent = traduireMessage(this.info);
    for (const [adresse, type] of this.types) {
      const cellule = this.ligne(adresse)?.children[1];
      if (cellule) cellule.textContent = traduireParam(type);
    }
    this.majChemin();
    this.rendre(this.assistant);
  }

  /** Modules du tableau courant, dans l'ordre du message. */
  private remplirModules(): void {
    this.champModule.replaceChildren(h("option", { value: "" }), ...panneau().modules.map((c) => h("option", { value: c.cle })));
  }

  private nommerModules(): void {
    [...this.champModule.options].forEach((o, i) => {
      const c = panneau().modules[i - 1];
      o.textContent = c ? rendre(c.nom) : t("palinc.aucun");
    });
  }

  /** Autre tableau choisi : ses modules, leurs textes et leurs tailles. */
  changerPanneau(): void {
    this.remplirModules();
    this.nommerModules();
    this.choisirModule();
  }

  /** Liaison choisie à l'étape 00 (par défaut : à travers le contrôleur). */
  liaisonChoisie(): CheminModules {
    return this.chemins.modules.checked ? "modules" : "modules_cotapi";
  }

  definirLiaison(c: CheminModules): void {
    this.chemins[c].checked = true;
    this.chemins[c].dispatchEvent(new Event("change")); // vitesse et format suivent
  }

  definirControleur(adresse: number): void {
    this.adresseControleur = String(adresse).padStart(3, "0");
    this.majChemin();
  }

  private majChemin(): void {
    const direct = this.liaisonChoisie() === "modules";
    this.avantCotapi.hidden = direct;
    this.controleur.hidden = direct;
    this.avantDirect.hidden = !direct;
    this.brancher.hidden = !direct;
    this.reparation.hidden = direct;
    this.autres.hidden = direct;
    this.ligneCavalier.hidden = direct;
    if (direct && this.cavalier.checked) {
      this.cavalier.checked = false;
      this.majCavalier();
    }
    // en direct, le n° de série se lit seulement
    this.serie.readOnly = direct;
    this.majLimites();
    this.controleur.textContent = t("palinc.p00.cotapi", { adresse: this.adresseControleur });
  }

  /** Comme Palinc_Test : la case met l'adresse 000 et la verrouille. */
  private majCavalier(): void {
    const pose = this.cavalier.checked;
    this.adresse.disabled = pose;
    if (pose) this.adresse.value = "0";
    this.majLimites();
  }

  /** Fichier du protocole : nom affiché, chemin complet en info-bulle. */
  definirChemin(chemin: string): void {
    this.chemin.textContent = chemin.split(/[\\/]/).pop() ?? chemin;
    this.chemin.title = chemin;
  }

  private courantRotation(): string {
    return this.grand.checked ? P.courant_rotation.grand : P.courant_rotation.petit;
  }

  nbPositions(): string {
    return this.radiosPositions.find((r) => r.checked)?.value ?? "62";
  }

  definirNbPositions(n: string): void {
    for (const r of this.radiosPositions) r.checked = r.value === n;
    this.majLimites();
  }

  definirAdresse(a: string): void {
    this.adresse.value = a;
    this.nouvelleAdresse.value = a;
    this.majLimites();
  }

  /** Champs envoyés avec chaque action. */
  champs(confirme = false): Champs {
    const proto = {} as ValeursProtocole;
    for (const [k, c] of Object.entries(this.protocole)) proto[k as keyof ValeursProtocole] = c.value;
    return {
      adresse: this.adresse.value,
      nouvelle_adresse: this.nouvelleAdresse.value,
      nb_positions: this.nbPositions(),
      grand: this.grand.checked,
      serie: this.serie.value,
      i_repos: this.iRepos.value,
      i_rot: this.iRot.value,
      position_calib: this.posCalib.value,
      position_essai: String(this.posEssai.valeur()),
      protocole: proto,
      remarque: this.remarque.value,
      confirme,
      place: this.champModule.value,
      cavalier: this.cavalier.checked,
      palette_visible: String(this.paletteVisible.valeur()),
      commande: this.commande.value,
      element: String(this.elementCalib.valeur()),
    };
  }

  /** Limites, type, compteurs, étiquette (selon les champs). */
  majLimites(): void {
    const nb = this.nbPositions();
    const type = P.type_par_positions[nb];
    // par le contrôleur, l'octet écrit : 42 = 62 palettes et plus de 180 mm
    const large = this.liaisonChoisie() === "modules_cotapi" && !!type && this.grand.checked;
    const octet = type === undefined ? "?" : ((large ? 0x40 : 0) | type).toString(16).padStart(2, "0");
    this.typeCode.textContent = t("palinc.type", { type: this.liaisonChoisie() === "modules_cotapi" ? octet : (type ?? "?") });
    this.limiteRot.textContent = t("palinc.limite_rotation", { limite: this.courantRotation() });
    const lim = P.limites_pulses[nb];
    this.limites.textContent = lim ? t("palinc.limites", { mini: lim[0], maxi: lim[1] }) : t("palinc.limites_aucune");
    const n = this.assistant.pulses2;
    this.pulses2.classList.toggle("dans", !!lim && n !== 0 && n >= lim[0] && n <= lim[1]);
    this.pulses2.classList.toggle("hors", !!lim && n !== 0 && (n < lim[0] || n > lim[1]));
    this.etiquette.textContent = this.adresse.value;
  }

  private moduleChoisi(): ModuleVue | undefined {
    return panneau().modules.find((c) => c.cle === this.champModule.value);
  }

  /** Texte imprimé sur la palette n° valeur du module choisi. */
  private textePour(valeur: string): string {
    const c = this.moduleChoisi();
    const pos = Number.parseInt(valeur, 10);
    if (!c || Number.isNaN(pos)) return "";
    if (pos >= 0 && pos < c.positions) return `« ${panneau().texte(c.cle, pos)} »`;
    return t("palinc.hors_plage", { maxi: c.positions - 1 });
  }

  majTextes(): void {
    this.texteEssai.textContent = this.textePour(String(this.posEssai.valeur()));
    this.texteCalib.textContent = this.textePour(this.posCalib.value);
  }

  /** Préremplit les cases 3 et 4 d'après le module choisi (tableau courant). */
  private choisirModule(): void {
    const c = this.moduleChoisi();
    if (!c) this.moduleSierre.textContent = "";
    else {
      const grand = c.largeur_mm > GRAND_MM;
      if (this.nbPositions() !== String(c.positions)) this.definirNbPositions(String(c.positions));
      if (this.grand.checked !== grand) {
        this.grand.checked = grand;
        this.grand.dispatchEvent(new Event("change"));
      }
      const rang = panneau().modules.indexOf(c);
      this.moduleSierre.textContent = t(grand ? "palinc.module_grand" : "palinc.module_petit", { positions: c.positions, rang });
    }
    this.majTextes();
  }

  /** Affiche l'état de l'assistant (étape, boutons, message). */
  rendre(a: Assistant): void {
    this.assistant = a;
    const page = a.page as Page;
    for (const [n, p] of Object.entries(this.pages)) p.hidden = Number(n) !== page;
    this.titre.textContent = t("palinc.titre", { n: RANG[page] ?? 1, total: 5, nom: t(`palinc.nom${String(page).padStart(2, "0")}` as CleTexte) });
    this.sousTitre.textContent = t("palinc.fenetre", { n: String(page).padStart(2, "0") });
    this.message.textContent = a.message ? traduireMessage(a.message) : "";
    for (const e of this.suite3) e.hidden = !a.calib_demarree;
    for (const e of this.suite4) e.hidden = !a.calib_validee;
    this.pulses1.textContent = String(a.pulses1);
    this.pulses2.textContent = String(a.pulses2);
    const n = this.navigation;
    const visibles: Record<Page, HTMLButtonElement[]> = {
      0: [n.demarrer],
      1: [n.redemarrer, n.precedent, n.suivant],
      2: [n.redemarrer, n.precedent, n.suivant],
      3: [n.redemarrer, n.precedent, n.suivant],
      4: a.calib_validee ? [n.redemarrer, n.precedent] : [n.redemarrer, n.precedent, n.suivant],
      5: [n.nePasProtocoler, n.protocoler],
    };
    for (const b of Object.values(n)) b.hidden = !visibles[page]?.includes(b);
    // calibration terminée (04) : « Redémarrer » devient l'action suivante
    n.redemarrer.classList.toggle("accent", page === 4 && a.calib_validee);
    for (const b of [n.redemarrer, n.suivant]) redecrire(b);
    this.majLimites();
  }

  /** Champs mis à jour par le Rust après une action. */
  appliquer(m: Maj): void {
    if (m.module_retire !== null) this.retirerModule(m.module_retire);
    if (m.module) this.majModule(m.module);
    if (m.cavalier !== null) {
      this.cavalier.checked = m.cavalier;
      this.majCavalier();
    }
    if (m.adresse !== null) this.definirAdresse(m.adresse);
    if (m.nouvelle_adresse !== null) this.nouvelleAdresse.value = m.nouvelle_adresse;
    if (m.nb_positions !== null) this.definirNbPositions(m.nb_positions);
    if (m.grand !== null && this.grand.checked !== m.grand) {
      this.grand.checked = m.grand;
      this.grand.dispatchEvent(new Event("change")); // courant et limites suivent
    }
    if (m.serie !== null) this.serie.value = m.serie;
    if (m.position_essai !== null) this.posEssai.definir(Number(m.position_essai));
    if (m.info_module !== null) {
      this.info = m.info_module;
      this.infoModule.textContent = traduireMessage(m.info_module);
    }
    if (m.protocole) for (const [k, v] of Object.entries(m.protocole)) this.protocole[k as keyof ValeursProtocole].value = v;
    if (m.remarque !== null) this.remarque.value = m.remarque;
    this.majTextes();
  }

  /** `cible` : liaison ouverte avec les modules, null sinon ; `tableau` : le
   *  port est ouvert pour l'affichage. Réparer et les autres fonctions
   *  n'existent que par le contrôleur. Un tableau sans plan d'adressage prouvé
   *  refuse toute écriture dans les modules (`ecritures`). */
  majBoutons(cible: CheminModules | null, libre: boolean, recherche: boolean, tableau = false): void {
    const vue = panneau().vue;
    this.enRecherche = recherche;
    this.noteBloque.hidden = vue.ecritures && !vue.bloque;
    this.texteBloque.textContent = vue.bloque ? rendre(vue.bloque) : t("panneau.ecriture_bloquee");
    const bloque: SourceInfo | null = vue.bloque ? () => (vue.bloque ? rendre(vue.bloque) : "") : null;
    const liaison: SourceInfo | null = bloque ?? (cible === null ? (tableau ? "info.palinc.tableau_connecte" : "info.palinc.non_connecte") : null);
    const raison: SourceInfo | null = liaison ?? (libre ? null : "etat.occupe");
    const bloquee: SourceInfo | null = bloque ?? (vue.ecritures ? null : "panneau.ecriture_bloquee");
    // par le contrôleur seulement (cachés en direct)
    const cotapi: SourceInfo | null = liaison ?? (cible === "modules_cotapi" ? null : "info.palinc.non_connecte");
    for (const b of [this.btLire, this.btAller, this.btTourner]) griser(b, raison);
    for (const b of [this.btStep, this.btStep3, this.btPulse1, this.btPulse2, this.btZero]) griser(b, bloquee ?? raison);
    for (const b of [this.btSauvegarder, this.btLireBrut]) griser(b, cotapi ?? raison);
    for (const b of [this.btReparer, this.btRestaurer, this.btTable]) griser(b, bloquee ?? cotapi ?? raison);
    griser(this.btTester, cotapi ?? (recherche ? null : raison));
    this.btTester.textContent = t(recherche ? "commun.arreter" : "palinc.tester");
    for (const r of Object.values(this.chemins)) r.disabled = cible !== null || !libre;
    this.posEssai.griser(null);
    griser(this.btChercher, recherche ? liaison : raison);
    this.btChercher.textContent = recherche ? t("commun.arreter") : t("palinc.rechercher");
    const occupe: SourceInfo | null = libre ? null : "etat.occupe";
    for (const b of Object.values(this.navigation)) griser(b, occupe);
    griser(this.navigation.demarrer, bloque ?? occupe);
    griser(this.navigation.suivant, bloque ?? (vue.ecritures ? occupe : "panneau.ecriture_bloquee"));
  }

  definirProgression(adresse: number | null): void {
    this.progression.textContent = adresse === null ? "" : t("palinc.progression", { adresse: String(adresse).padStart(3, "0") });
  }

  // ------------------------------------------------------------ liste des modules
  viderTable(): void {
    this.corpsTable.replaceChildren(h("tr", { class: "vide" }, h("td", { colSpan: 3 }, t("palinc.aucun_module"))));
  }

  private viderTableSiVide(): void {
    if (this.corpsTable.querySelector("tr.vide")) this.viderTable();
  }

  resultatsRecherche(r: ResultatModules): void {
    this.viderTable();
    for (const l of r.lignes) this.majModule(l);
    if (r.unique !== null) this.definirAdresse(String(r.unique)); // un seul module branché : comme Palinc
    this.rendre(r.assistant);
  }

  private ligne(adresse: number): HTMLTableRowElement | undefined {
    return this.corpsTable.querySelector<HTMLTableRowElement>(`tr[data-adresse="${adresse}"]`) ?? undefined;
  }

  private retirerModule(adresse: number): void {
    this.ligne(adresse)?.remove();
    if (!this.corpsTable.querySelector("tr[data-adresse]")) this.viderTable();
  }

  majModule(l: LigneModule): void {
    this.corpsTable.querySelector("tr.vide")?.remove();
    this.types.set(l.adresse, l.type_texte);
    const cellules = [String(l.adresse).padStart(3, "0"), traduireParam(l.type_texte), l.position].map((x) => h("td", {}, x));
    const existante = this.ligne(l.adresse);
    if (existante) {
      existante.replaceChildren(...cellules);
      return;
    }
    const tr = h("tr", { "data-adresse": String(l.adresse), tabIndex: 0, "aria-selected": "false" }, ...cellules);
    const choisir = () => {
      for (const x of this.corpsTable.querySelectorAll("tr")) x.setAttribute("aria-selected", String(x === tr));
      this.definirAdresse(String(l.adresse));
      const pos = tr.children[2]?.textContent ?? "";
      if (pos !== "" && pos !== "?") this.posEssai.definir(Number(pos));
      this.majTextes();
    };
    tr.addEventListener("click", choisir);
    tr.addEventListener("keydown", (e) => {
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        choisir();
      }
    });
    // ordre des adresses
    const suivante = [...this.corpsTable.querySelectorAll<HTMLTableRowElement>("tr[data-adresse]")].find(
      (x) => Number(x.dataset.adresse) > l.adresse,
    );
    this.corpsTable.insertBefore(tr, suivante ?? null);
  }
}
