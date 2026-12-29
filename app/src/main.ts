// Point d'entrée de l'interface : en-tête (Paramètres, vues, état de la
// liaison, Connecter), vues Affichage et Programmation des modules, journal
// repliable, barre d'état. Logique des boutons reprise de fia_gui.py ; toute
// opération série passe par le fil série Rust.

import "./styles/jetons.css";
import "./styles/base.css";
import "./styles/composants.css";
import "./styles/vues.css";
import { api, messageErreur, texteErreur } from "./api";
import { appliquer, calculer, type AccentSysteme, type Apparence, type Calcul, type Jeu, type Mode } from "./apparence/theme";
import { deroulante, h, icone, option, paragraphes, type Icone } from "./dom";
import {
  LANGUES,
  PSEUDO,
  definirLangue,
  langue,
  m,
  nomLangue,
  rendre,
  resoudreLangue,
  t,
  traduireMessage,
  traduireParam,
  type Cle as CleTexte,
  type MessageCle,
  type Texte,
} from "./i18n";
import { Preferences, clesAReinitialiser, defauts, estReglage } from "./preferences";
import { PageApparence } from "./vues/apparence";
import { Assistant, type ResultatTest } from "./vues/assistant";
import { PageParametres, type SectionParametres } from "./vues/parametres";
import { ControleDuree } from "./composants/duree";
import { LigneReglage, sourcePreference, type Source } from "./composants/reglage";
import { confirmer } from "./composants/dialogue";
import { calqueOuvert, fermerCalque, ouvrirCalque } from "./composants/calques";
import { Journal, heureLocale } from "./composants/journal";
import { MisesAJour } from "./maj";
import { champNombre, type ChampNombre } from "./composants/nombre";
import { Segmente } from "./composants/segmente";
import { ListePalettes, type ModeObsoletes } from "./composants/selecteur";
import { griser, info, redecrire, retraduireInfos, type SourceInfo } from "./composants/infobulle";
import { ChoixTableau } from "./composants/choix_panneau";
import { PREF_BINI_TERMINUS, PREF_COMPOSITIONS, PREF_MOTS_VOIE, PREF_OBSOLETES_PERSO, PREF_ORDRES_CONFIRMES, PREF_PANNEAU, PREF_PANNEAU_SIMULATEUR } from "./cles_panneau";
import { changerPanneau, definirMotsVoie, panneau } from "./panneau";
import { mesureurCanvas } from "./palettes/rendu";
import { RACCOURCIS, action as actionRaccourci, utilisable, type Action as ActionRaccourci } from "./raccourcis";
import { LICENCES, texteLicences } from "./licences";
import { ouvrirDocument } from "./composants/document";
import { tables } from "./tables";
import type { ActionPalinc, ChoixPanneau, Cible, Demarrage, EtatGare, EtatService, Geometrie, InfoPort, Liaison, Niveau, PanneauVue, Reglages, Theme, Veille, Vue } from "./types";
import { VueAffichage } from "./vues/affichage";
import { GARE_ARRETEE } from "./vues/suivi";
import { VueModules } from "./vues/modules";
import { jouerCapture } from "./capture";
import { actionStatut, pourStatut, premierePhrase, resumeAlerte, suiviDeconnexion, type ActionStatut } from "./statut";

const T = tables.textes;
const K = tables.constantes;
const BAUDS = ["1200", "2400", "4800", "7200", "9600", "14400", "19200"];
const FORMATS = ["7E1", "8N1", "8N2", "7O1", "8E1"];
/** Vitesse et format vérifiés : à travers le contrôleur, ceux du tableau. */
const profil = (c: Cible) => T.profils[c === "modules" ? "modules" : "tableau"];
const THEMES: Theme[] = ["system", "light", "dark"];
const PREF_OBSOLETES = "disposition.palettes_obsoletes";
/** Durée de l'affichage en minutes (0 : sans limite), puis veille du tableau. */
const PREF_DUREE = "affichage.duree_min";
const PREF_VEILLE = "affichage.veille";
/** Tableaux dont on garde la composition ou l'accord (preferences/schema.json). */
const TABLEAUX_RETENUS = 300;

/** Description du bouton d'action de la barre d'état. */
const ACTIONS_INFO: Readonly<Record<ActionStatut, CleTexte>> = {
  actualiser_ports: "info.ports",
  connexion: "info.action_connexion",
  reconnecter: "info.action_reconnecter",
  aide: "info.aide",
  panneau: "info.action_panneau",
};

export class App {
  readonly racine = document.getElementById("app") as HTMLElement;
  readonly mesureur = mesureurCanvas();
  readonly liste = new ListePalettes(this.mesureur, (cle, position) => this.changerObsolete(cle, position));
  etat: EtatService = { connecte: false, cible: null, port: null, occupe: false, recherche: null, simulateur: false };
  vue: Vue = "affichage";
  journalOuvert = false;
  /** Mode capture seulement : dernières touches vues par les raccourcis. */
  touchesRecues: string[] = [];
  readonly assistant: Assistant;
  readonly maj: MisesAJour;
  /** Test de liaison de l'assistant : messages du journal reçus pendant la connexion. */
  private espionJournal: ((texte: Texte) => void) | null = null;
  /** La liaison est tombée sans que l'utilisateur l'ait demandé. */
  liaisonPerdue = false;
  private deconnexionDemandee = false;
  private minuterieSauvegarde: number | undefined;
  private pret = false;
  private readonly textes: { el: HTMLElement; cle: CleTexte; attribut?: string }[] = [];

  // en-tête
  readonly btParametres: HTMLButtonElement;
  readonly vues: Segmente<Vue>;
  readonly etatLiaison = h("span", { class: "pastille", role: "status" });
  readonly activite = h("span", { class: "activite", hidden: true });
  readonly badge = h("span", { class: "badge", hidden: true });
  readonly btConnecter = h("button", { type: "button", class: "bouton accent bouton-connecter" });
  // paramètres (page, lot 4)
  readonly parametres: PageParametres;
  readonly port = h("select", { class: "champ", id: "port" });
  /** Nom Windows de l'adaptateur, sous la liste (jamais tronqué). */
  readonly descriptionPort = h("span", { class: "secondaire legende suite" });
  private ports: InfoPort[] = [];
  readonly btPorts = h("button", { type: "button", class: "bouton carre" }, icone("arrow_clockwise"));
  readonly baud = h("select", { class: "champ", id: "baud" }, ...BAUDS.map((b) => option(b)));
  readonly format = h("select", { class: "champ", id: "format" }, ...FORMATS.map((f) => option(f)));
  readonly liaisons: Record<Liaison, HTMLInputElement> = {
    envoi_seul: h("input", { type: "radio", name: "liaison", id: "liaison-envoi", value: "envoi_seul" }),
    relecture: h("input", { type: "radio", name: "liaison", id: "liaison-relecture", value: "relecture" }),
  };
  readonly adresse: ChampNombre;
  readonly rts = h("input", { type: "checkbox", id: "rts" });
  readonly verifier = h("input", { type: "checkbox", id: "verifier", checked: true });
  readonly delai: ChampNombre;
  readonly maintenir = h("input", { type: "checkbox", id: "maintenir" });
  readonly btReinit = h("button", { type: "button", class: "bouton" });
  readonly btChercher = h("button", { type: "button", class: "bouton" });
  /** Mode (clé `theme` de reglages.json) : état seul, choisi dans la section
   *  Apparence (contrôle segmenté de la page Apparence). */
  readonly theme = h("select", { class: "champ", id: "theme" }, ...THEMES.map((v) => option(v)));
  readonly langue = h("select", { class: "champ", id: "langue" });
  /** Paramètres > Gare et tableau. */
  readonly choixTableau: ChoixTableau;
  /** Palettes changées à la main : montré seulement s'il y en a. */
  private readonly groupeObsoletes = h("div", { class: "groupe-parametres", hidden: true });
  /** Ce qui ne sert qu'avec la relecture (caché en « envoi seul »). */
  private readonly ligneVerifier = h("div", { class: "ligne serree" });
  // calques
  readonly aide = h("div", { class: "calque aide", popover: "manual", role: "dialog" });
  // barre d'état
  readonly btJournal = h("button", { type: "button", class: "bouton discret petit", "aria-expanded": "false" });
  readonly alerte = h("button", { type: "button", class: "alerte-tableau", hidden: true });
  readonly statut = h("span", { class: "statut", role: "status" });
  /** Action proposée pour le message ou l'alerte affichés (hors role=status :
   *  un bouton dans une zone annoncée serait relu à chaque message). */
  readonly btAction = h("button", { type: "button", class: "bouton discret petit action-statut", hidden: true });
  /** Alerte du tableau annoncée aux lecteurs d'écran : le bouton d'alerte
   *  remplace la zone role=status, il ne serait pas lu. */
  private readonly annonceAlerte = h("span", { class: "lecteur", role: "alert" });
  private actionCourante: ActionStatut | null = null;
  readonly resume = h("span", { class: "resume" });
  readonly btAide = h("button", { type: "button", class: "bouton petit carre", "aria-expanded": "false" }, icone("question_circle", undefined, true));
  /** Statut et alertes gardés en codes : retraduits au changement de langue. */
  private statutTexte: Texte = m("etat.pret");
  private statutNiveau: Niveau = "info";
  private alertesCourantes: Texte[] = [];
  // vues
  readonly journal: Journal;
  readonly affichage: VueAffichage;
  readonly modules: VueModules;
  // apparence (lot 2)
  readonly prefs: Preferences;
  pageApparence: PageApparence;
  accentSysteme: AccentSysteme | null;
  /** Jeu en cours d'édition, montré en direct (null : aucun). */
  private jeuApercu: Jeu | null = null;
  calculCourant: Calcul;
  /** Carte « Valeurs vérifiées sur le tableau » (C14), section Connexion. */
  private readonly carteVerifiee = h("div", { class: "groupe-parametres carte-verifiee" });
  private readonly confidentialite = h("div", { class: "colonne" });
  private readonly apropos = h("div", { class: "colonne" });
  /** Ligne « Journal ouvert » des paramètres, prévenue quand le journal bascule. */
  private surJournalBascule: (() => void) | null = null;
  /** Commandes parties, sans réponse encore (« envoi », « gare »). */
  private readonly enCours = new Set<string>();
  /** Question sur l'ordre des modules à l'écran. */
  private questionOuverte = false;
  /** Sous « Maintenir l'affichage », et seulement s'il est coché. */
  private controleDuree!: ControleDuree;
  private ligneDuree!: LigneReglage;
  private ligneVeille!: LigneReglage;
  /** État des paramètres à l'ouverture de la page (« Annuler les modifications »). */
  private instantane: { prefs: Record<string, unknown>; theme: Theme; journal: boolean } | null = null;
  /** Réapplications regroupées : une rafale de changements = un seul passage. */
  private readonly differes = new Set<() => void>();
  /** Composition de Sierre (reglages.json, partagé avec Python) : gardée telle
   *  quelle quand un autre tableau est choisi. */
  private compositionSierre: Reglages["composition"];
  private readonly reappliquer = (): void => void this.appliquerApparence();
  private readonly relangue = (): void => this.changerLangue();

  constructor(readonly d: Demarrage) {
    // couleurs appliquées avant toute construction : la fenêtre, encore
    // invisible, n'apparaît qu'avec les bonnes couleurs (contrainte 7)
    this.prefs = new Preferences(d.preferences, async (v) => {
      try {
        const refus = await api.enregistrerPreferences(v);
        for (const x of refus) this.log(m("preferences.erreur", { chemin: this.d.chemin_preferences, erreur: x }), "alerte");
      } catch (e) {
        this.log(messageErreur(e), "alerte");
      }
    });
    // langue choisie avant toute construction (textes, titre : contrainte 7)
    definirLangue(this.langueEffective());
    changerPanneau(d.panneau);
    definirMotsVoie(this.prefs.get(PREF_MOTS_VOIE));
    this.compositionSierre = d.reglages.composition;
    this.liste.mode = this.prefs.get<ModeObsoletes>(PREF_OBSOLETES);
    this.liste.traduire();
    this.accentSysteme = d.accent_systeme;
    this.theme.value = d.reglages.theme;
    this.calculCourant = this.appliquerApparence();
    this.btParametres = h("button", { type: "button", class: "bouton discret", "aria-expanded": "false" }, icone("navigation"), this.fixe(h("span", {}), "entete.parametres"));
    this.vues = new Segmente<Vue>(
      [
        { valeur: "affichage", texte: t("vue.affichage"), info: "info.vue_affichage", touches: RACCOURCIS["vue-affichage"].touches },
        { valeur: "modules", texte: t("vue.modules"), info: "info.vue_modules", touches: RACCOURCIS["vue-modules"].touches },
      ],
      "affichage",
      t("vue.choix"),
      (v) => this.montrerVue(v),
    );
    this.adresse = champNombre({ mini: 0, maxi: 255, defaut: K.adresse_defaut, id: "adresse", chiffres: 3, auChangement: () => this.adresseChangee() });
    this.delai = champNombre({
      mini: K.delai_verif_min_s, maxi: K.delai_verif_max_s, defaut: K.delai_verif_s, id: "delai",
      auChangement: () => {
        this.pousserParametres();
        this.planifierSauvegarde();
      },
    });
    this.journal = new Journal((actif) => this.prefs.set("journal.detail_octets", actif));
    this.affichage = new VueAffichage(this.mesureur, this.liste, {
      composition: () => {
        void this.composer();
        this.affichage.suivi.oublierArret();
        this.retenirComposition();
        this.planifierSauvegarde();
      },
      afficher: () => void this.seule("envoi", () => this.afficher()),
      effacer: () => void this.seule("envoi", () => this.operation(api.effacer())),
      bini: () => void this.seule("envoi", () => this.bini()),
      basculerGare: () => void this.seule("gare", () => this.basculerGare()),
      reglerBini: (actif) => this.prefs.set(PREF_BINI_TERMINUS, actif),
      choisirPanneau: () => this.ouvrirParametres("panneau"),
      lireEtat: () => void this.lireEtat(),
      maintenant: () => this.maintenant(),
      activerRelecture: () => {
        this.liaisons.relecture.checked = true;
        this.changerLiaison();
      },
      detailsBascules: (ouverts) => this.prefs.set("disposition.details_techniques", ouverts),
    }, d.simulateur && !d.capture);
    this.modules = new VueModules({
      cheminChange: () => {
        if (!this.etat.connecte) this.appliquerProfil();
        this.majBoutons();
      },
      palinc: (a) => void this.palinc(a),
      demarrer: () => void this.demarrer(),
      chercher: () => this.chercherModules(),
      ouvrirDossier: () => api.ouvrirDossierPalinc().catch((e) => this.log(messageErreur(e), "erreur")),
    });
    this.pageApparence = this.creerPageApparence();
    this.maj = this.creerMaj();
    this.choixTableau = this.creerChoixTableau();
    this.parametres = new PageParametres(this.construireSections(), {
      quitter: () => this.quitterParametres(),
      changerSection: (id, suite) => this.changerSection(id, suite),
      annuler: () => this.annulerParametres(),
      toutReinitialiser: () => void this.toutReinitialiser(),
    });
    this.assistant = this.creerAssistant();
    this.construire();
    this.traduire();
    this.prefs.abonner((cle) => {
      if (cle.startsWith("apparence.")) this.differer(this.reappliquer);
      if (cle === "general.langue" || cle === "avance.mode_developpeur") this.differer(this.relangue);
      if (cle === "disposition.details_techniques") this.affichage.montrerDetails(this.prefs.get<boolean>(cle));
      if (cle === "mises_a_jour.au_demarrage") {
        // réglé dans Paramètres ou dans l'assistant : la question ne se pose plus
        this.prefs.set("mises_a_jour.choix_fait", true);
        this.maj.choixConnu();
      }
      if (cle === "journal.detail_octets") this.appliquerDetailOctets();
      if (cle === "journal.lignes_max") this.journal.definirMax(this.prefs.get<number>(cle));
      if (cle === PREF_OBSOLETES) {
        this.liste.mode = this.prefs.get<ModeObsoletes>(cle);
        this.affichage.rafraichirSelecteurs();
      }
      if (cle === PREF_BINI_TERMINUS) this.biniTerminusChange();
      if (cle === PREF_MOTS_VOIE) this.motsVoieChanges();
      if (cle === PREF_DUREE || cle === PREF_VEILLE) {
        this.pousserParametres();
        this.majVeille();
      }
    });
    this.affichage.montrerDetails(this.prefs.get<boolean>("disposition.details_techniques"));
    this.journal.definirMax(this.prefs.get<number>("journal.lignes_max"));
    // mode Système : Windows passe en clair / sombre ; thème de contraste Windows
    for (const requete of ["(prefers-color-scheme: dark)", "(forced-colors: active)"]) {
      window.matchMedia(requete).addEventListener("change", () => this.appliquerApparence());
    }
  }

  /** Exécute f une fois, après la rafale de changements en cours. */
  private differer(f: () => void): void {
    if (!this.differes.size) {
      queueMicrotask(() => {
        const l = [...this.differes];
        this.differes.clear();
        for (const g of l) g();
      });
    }
    this.differes.add(f);
  }

  /** « Détail (octets) » : case du journal et fil série d'après la préférence. */
  private appliquerDetailOctets(): void {
    const actif = this.prefs.get<boolean>("journal.detail_octets");
    this.journal.detail.checked = actif;
    void api.detailOctets(actif).catch(() => undefined);
  }

  /** Page Apparence (reconstruite au changement de langue, page fermée). */
  private creerPageApparence(): PageApparence {
    return new PageApparence({
      prefs: this.prefs,
      theme: () => this.theme.value as Theme,
      choisirTheme: (v) => void this.choisirTheme(v),
      accentSysteme: () => this.accentSysteme,
      calcul: () => this.calculCourant,
      previsualiser: (j) => {
        this.jeuApercu = j;
        this.appliquerApparence();
      },
      exporter: async (j) => {
        try {
          const chemin = await api.exporterJeu(j, `${j.id}.json`, t("apparence.perso.exporter_titre"), t("apparence.perso.filtre"));
          if (chemin) this.log(m("apparence.perso.exporte", { chemin }), "ok");
        } catch (e) {
          const erreurs = Array.isArray(e) ? e.map((m) => traduireMessage(m as never)).join(" ") : texteErreur(e);
          this.log(erreurs, "erreur");
        }
      },
      importer: () => api.importerJeu(t("apparence.perso.importer_titre"), t("apparence.perso.filtre")),
    });
  }

  // ================================================================== assistant
  /** Assistant de démarrage : mêmes contrôles et chemins que la page
   *  Paramètres (langue, mode, port, liaison) et que « Connecter ». */
  private creerAssistant(): Assistant {
    return new Assistant({
      langues: () => [...this.langue.options].map((o) => ({ valeur: o.value, libelle: o.text, lang: o.lang })),
      langue: () => this.prefs.get<string>("general.langue"),
      choisirLangue: (v) => this.prefs.set("general.langue", v),
      theme: () => this.theme.value as Theme,
      choisirTheme: (v) => void this.choisirTheme(v),
      ports: () => [...this.port.options].map((o) => ({ nom: o.value, libelle: o.text })),
      port: () => this.portChoisi(),
      choisirPort: (v) => {
        this.port.value = v;
        this.port.dispatchEvent(new Event("change"));
      },
      actualiserPorts: () => this.rafraichirPorts(),
      choixTableau: () => this.creerChoixTableau(),
      liaison: () => (this.envoiSeul() ? "envoi_seul" : "relecture"),
      choisirLiaison: (v) => {
        this.liaisons[v].checked = true;
        this.changerLiaison();
      },
      connecte: () => this.etat.connecte,
      testImpossible: () => (this.etat.connecte ? t("assistant.test.connecte", { port: this.etat.port ?? "" }) : this.etat.occupe ? t("assistant.test.occupe") : null),
      tester: () => this.testerLiaison(),
      suiviActif: () => this.affichage.suivi.etat.actif,
      // en capture (toujours simulée) : montré pour vérifier sa mise en page,
      // jamais cliqué
      simulateurPropose: () => !this.d.simulateur || this.d.capture !== null,
      essayerSimulateur: () => void this.relancer(true),
      majAuDemarrage: () => this.prefs.get<boolean>("mises_a_jour.au_demarrage"),
      choisirMaj: (v) => this.prefs.set("mises_a_jour.au_demarrage", v),
      fait: () => {
        this.prefs.set("general.assistant_fait", true);
        // la case des mises à jour est à la première étape : elle a été vue
        this.prefs.set("mises_a_jour.choix_fait", true);
        this.maj.choixConnu();
        void this.prefs.maintenant();
        void this.maj.auDemarrage();
      },
    });
  }

  /** Ouvre l'assistant (vue Affichage : profil du tableau, 9600 7E1). */
  ouvrirAssistant(etape?: string): void {
    this.quitterParametres(() => {
      fermerCalque();
      if (this.vue !== "affichage" && !this.etat.connecte) this.montrerVue("affichage");
      this.assistant.ouvrir(etape);
    });
  }

  /** Test de l'assistant : la connexion de « Connecter ». Un suivi en cours est
   *  d'abord arrêté, sinon il enverrait son train : aucun affichage ne part.
   *  Résultat lu dans les messages du journal reçus jusqu'à l'état
   *  « connecté, libre », publié après eux par le fil série. */
  private async testerLiaison(): Promise<ResultatTest> {
    const port = this.portChoisi();
    const vus: Texte[] = [];
    this.espionJournal = (x) => vus.push(x);
    try {
      this.pousserParametres();
      if (this.affichage.suivi.etat.actif) this.definirGare(await api.gareArreter());
      await api.connecter({ port, bauds: Number(this.baud.value), format: this.format.value, cible: "tableau", rts_emission: this.rts.checked });
      for (let i = 0; i < 60 && !(this.etat.connecte && !this.etat.occupe); i++) await new Promise((r) => window.setTimeout(r, 50));
    } catch (e) {
      return { niveau: "erreur", texte: messageErreur(e) };
    } finally {
      this.espionJournal = null;
    }
    if (this.envoiSeul()) return { niveau: "ok", texte: m("assistant.test.ouvert", { port }) };
    const cle = (c: string) => vus.find((x): x is MessageCle => typeof x !== "string" && x.cle === c);
    const silence = cle("service.pas_de_reponse");
    const alerte = cle("service.alerte");
    if (!silence && !alerte) return { niveau: "ok", texte: m("assistant.test.repond", { port, adresse: String(this.adresse.valeur()).padStart(3, "0") }) };
    // échec : port refermé (chemin de « Déconnecter » : pas une liaison
    // perdue) pour pouvoir changer de port ou d'interrupteur et refaire le test
    await this.basculerConnexion();
    for (let i = 0; i < 60 && (this.etat.connecte || this.etat.occupe); i++) await new Promise((r) => window.setTimeout(r, 50));
    if (silence) return { niveau: "erreur", texte: silence };
    return { niveau: "alerte", texte: m("assistant.test.alerte", { port, alerte: alerte?.params?.alerte ?? "" }) };
  }

  /** Relance avec ou sans le simulateur : enregistrée comme à la fermeture. */
  async relancer(simulateur: boolean): Promise<void> {
    await this.toutEnregistrer();
    try {
      await api.relancer(simulateur);
    } catch (e) {
      this.log(messageErreur(e), "erreur");
    }
  }

  // ================================================================== mises à jour
  private creerMaj(): MisesAJour {
    return new MisesAJour({
      version: this.d.version,
      horsLigne: this.d.simulateur || this.d.capture !== null,
      chercher: api.majChercher,
      telecharger: api.majTelecharger,
      installer: api.majInstaller,
      enregistrer: () => this.toutEnregistrer(),
      empechement: () => {
        const e = this.etat;
        if (e.occupe) return m("maj.attendre_fin");
        return e.connecte && e.cible !== "tableau" ? m("maj.modules_connectes") : null;
      },
      auDemarrage: () => this.prefs.get<boolean>("mises_a_jour.au_demarrage"),
      choixFait: () => this.prefs.get<boolean>("mises_a_jour.choix_fait"),
      choisir: (v) => {
        this.prefs.set("mises_a_jour.au_demarrage", v);
        this.prefs.set("mises_a_jour.choix_fait", true);
      },
      // discret : au journal seulement (PC sans Internet : pas d'alerte dans la
      // barre d'état à chaque démarrage)
      log: (texte, niveau, discret) => (discret ? this.journal.ajouter(heureLocale(), texte, niveau) : this.log(texte, niveau)),
      messageErreur,
    });
  }

  // ================================================================== langue
  /** Langues préférées de Windows (lues par le Rust), sinon celles de WebView2. */
  private languesSysteme(): readonly string[] {
    return this.d.langues_systeme.length ? this.d.langues_systeme : navigator.languages;
  }

  /** Langue effective : le choix des préférences ; la pseudo-langue
   *  seulement en mode développeur. */
  private langueEffective(): string {
    const choix = this.prefs.get<string>("general.langue");
    const permis = choix !== PSEUDO || this.prefs.get<boolean>("avance.mode_developpeur");
    return resoudreLangue(permis ? choix : "systeme", this.languesSysteme());
  }

  /** Liste des langues, chacune nommée dans sa langue (attribut lang). */
  private remplirLangues(): void {
    const choix = this.prefs.get<string>("general.langue");
    const systeme = resoudreLangue("systeme", this.languesSysteme());
    const options = [option("systeme", t("langue.systeme", { langue: nomLangue(systeme) }))];
    for (const l of LANGUES) {
      const o = option(l, nomLangue(l));
      o.lang = l;
      options.push(o);
    }
    if (this.prefs.get<boolean>("avance.mode_developpeur") || choix === PSEUDO) options.push(option(PSEUDO, t("langue.pseudo")));
    this.langue.replaceChildren(...options);
    this.langue.value = choix;
  }

  /** Changement de langue à chaud (application non relancée) : toutes les vues se retraduisent,
   *  le journal et la barre d'état aussi (gardés en codes). */
  changerLangue(): void {
    definirLangue(this.langueEffective());
    void api.definirLangue(langue()).catch(() => undefined);
    // page Apparence reconstruite (textes construits une fois), même visible
    const ancienne = this.pageApparence;
    this.pageApparence = this.creerPageApparence();
    ancienne.detruire();
    this.parametres.remplacerContenu("apparence", this.pageApparence.element);
    this.traduire();
  }

  /** Élément dont le texte (ou un attribut) vient d'une clé : retraduit au changement de langue. */
  private fixe<E extends HTMLElement>(el: E, cle: CleTexte, attribut?: string): E {
    this.textes.push(attribut ? { el, cle, attribut } : { el, cle });
    return el;
  }

  // ================================================================== construction
  private construire(): void {
    const barre = h(
      "header",
      { class: "barre" },
      this.btParametres,
      h("span", { class: "separateur" }),
      this.vues.element,
      h("span", { class: "espace" }),
      this.badge,
      this.activite,
      this.etatLiaison,
      this.btConnecter,
    );
    const zone = h("main", { class: "zone" }, this.affichage.element, this.modules.element, this.parametres.element);
    this.journal.element.hidden = true;
    const etat = h("footer", { class: "barre-etat" }, this.btJournal, this.alerte, this.statut, this.btAction, this.resume, this.btAide, this.annonceAlerte);
    // bandeau dans la rangée de l'en-tête : la grille de la fenêtre ne change pas
    const haut = h("div", { class: "haut-fenetre" }, barre, this.maj.bandeau, this.maj.annonce);
    this.racine.replaceChildren(haut, zone, this.journal.element, etat);
    document.body.append(this.aide);

    this.btParametres.addEventListener("click", () => this.basculerParametres());
    this.btConnecter.addEventListener("click", () => void this.basculerConnexion());
    this.btJournal.addEventListener("click", () => this.basculerJournal());
    this.alerte.addEventListener("click", () => this.basculerJournal(true));
    this.btAide.addEventListener("click", () => this.basculerAide());
    this.btAction.addEventListener("click", () => this.executerAction());
    this.badge.hidden = !this.d.simulateur;
    const a = this.affichage;
    info(this.btConnecter, () => t(this.etat.connecte ? "info.deconnecter" : this.trainALaConnexion() ? "info.connecter_suivi" : "info.connecter"));
    info(this.btPorts, "info.ports");
    // réglages figés port ouvert : la raison, comme sur un bouton
    for (const w of [this.port, this.baud, this.format, this.rts]) info(w, () => (this.etat.connecte ? t("info.ports_connecte") : ""));
    info(this.btReinit, "info.break");
    info(this.btChercher, () => t(this.etat.recherche === "tableau" ? "info.arreter_recherche" : "info.chercher_tableau"));
    info(a.btEffacer, "affichage.effacer_info");
    info(a.btBini, () => `${t("affichage.bini_info", { textes: panneau().textesBini() })}\n${t("affichage.bini_tenue")}`);
    info(a.btMaintenant, "info.maintenant");
    info(a.btDetails, "info.details");
    info(this.alerte, () => [...this.alertesCourantes.map(rendre), t("info.alerte")].join("\n"));
    info(this.btAction, () => t(this.actionCourante === "reconnecter" && this.trainALaConnexion() ? "info.connecter_suivi" : this.actionCourante ? ACTIONS_INFO[this.actionCourante] : "info.aide"));
    // phase de capture : avant les contrôles (Ctrl+Entrée n'ouvre pas la
    // liste d'un sélecteur) et même si un contrôle arrête la propagation
    window.addEventListener("keydown", (e) => this.raccourci(e), true);
    // menu contextuel de WebView2 : entrées du navigateur partout (raccourcis.ts)
    document.addEventListener("contextmenu", (e) => e.preventDefault());
  }

  // ================================================================== raccourcis
  private raccourci(e: KeyboardEvent): void {
    const r = actionRaccourci(e, {
      dialogue: document.querySelector("dialog[open]") !== null,
      liste: calqueOuvert()?.classList.contains("liste-palettes") ?? false,
      parametres: this.parametres.ouverte(),
    });
    // témoin de capture (outils/verifier_touches.ps1) : touches reçues
    if (this.d.capture) this.touchesRecues = [...this.touchesRecues.slice(-11), `${e.ctrlKey ? "C+" : ""}${e.altKey ? "A+" : ""}${e.shiftKey ? "M+" : ""}${e.key}/${e.code}=${r ?? "-"}`];
    if (!r) return;
    e.preventDefault();
    if (r === "bloquer") return;
    e.stopPropagation();
    this.executer(r);
  }

  /** Exécute un raccourci par le vrai contrôle : rien s'il est inactif ou caché. */
  executer(a: ActionRaccourci): void {
    if (a === "vue-affichage" || a === "vue-modules") {
      const v: Vue = a === "vue-affichage" ? "affichage" : "modules";
      if (this.vue !== v) this.montrerVue(v);
      return;
    }
    const b = { envoyer: this.affichage.btAfficher, lire: this.affichage.btEtat, journal: this.btJournal, parametres: this.btParametres, aide: this.btAide }[a];
    if (utilisable(b)) b.click();
  }

  /** Raccourcis annoncés : aria-keyshortcuts et infobulle « action (touches) ». */
  private majRaccourcis(): void {
    const boutons: [HTMLButtonElement, ActionRaccourci, SourceInfo][] = [
      [this.affichage.btAfficher, "envoyer", "info.envoyer"],
      [this.affichage.btEtat, "lire", "info.lire_etat"],
      [this.btJournal, "journal", "info.journal"],
      [this.btParametres, "parametres", "info.parametres"],
      [this.btAide, "aide", "info.aide"],
    ];
    for (const [b, a, source] of boutons) {
      const r = RACCOURCIS[a];
      b.setAttribute("aria-keyshortcuts", r.aria);
      info(b, source, r.touches);
    }
  }

  /** Liste des raccourcis (aide « ? »). */
  private listeRaccourcis(): HTMLElement {
    const lignes = (Object.keys(RACCOURCIS) as ActionRaccourci[]).flatMap((a) => [h("dt", {}, t(RACCOURCIS[a].touches)), h("dd", {}, t(RACCOURCIS[a].libelle))]);
    // dans la liste des palettes seulement : l'espace seule va à la recherche
    lignes.push(h("dt", {}, t("raccourci.obsolete")), h("dd", {}, t("raccourci.action.obsolete")));
    return h("div", {}, h("h3", {}, t("raccourci.titre")), h("dl", { class: "raccourcis" }, ...lignes));
  }

  /** Sections de la page Paramètres : contrôles de l'App (déplacés, pas
   *  recréés) et page Apparence intégrée. */
  private construireSections(): SectionParametres[] {
    this.port.addEventListener("change", () => {
      const p = this.ports.find((x) => x.nom === this.portChoisi());
      const description = p ? traduireParam(p.description) : "";
      this.descriptionPort.textContent = p ? (description === p.nom ? "" : description) : this.portChoisi() ? t("ports.absent_aide") : "";
      this.descriptionPort.hidden = !this.descriptionPort.textContent;
      this.majResume();
      this.modules.port.textContent = this.portChoisi() || t("ports.aucun");
      this.planifierSauvegarde();
    });
    this.btPorts.addEventListener("click", () => void this.rafraichirPorts());
    for (const s of [this.baud, this.format]) s.addEventListener("change", () => this.majResume());
    for (const r of Object.values(this.liaisons)) r.addEventListener("change", () => this.changerLiaison());
    this.verifier.addEventListener("change", () => {
      this.pousserParametres();
      this.majBoutons();
    });
    this.maintenir.addEventListener("change", () => {
      this.pousserParametres();
      this.majVeille();
      this.planifierSauvegarde();
    });
    this.btReinit.addEventListener("click", () => void this.operation(api.reinitialiser().then(() => this.affichage.definirEnvoi(null))));
    this.btChercher.addEventListener("click", () => this.chercherTableau());
    this.langue.addEventListener("change", () => this.prefs.set("general.langue", this.langue.value));
    this.rts.addEventListener("change", () => this.majVerifie());
    this.delai.input.addEventListener("change", () => this.majVerifie());
    const libelle = (pour: string, cle: CleTexte, haut = false) => this.fixe(h("label", { for: pour, class: haut ? "haut" : undefined }), cle);
    const p = this.prefs;
    const ligne = (cle: string, source: Source = sourcePreference(p, cle), controle?: HTMLElement) => new LigneReglage(cle, source, controle);
    const groupe = (...lignes: LigneReglage[]) => h("div", { class: "groupe-parametres" }, ...lignes.map((l) => l.element));
    const generique = (id: string, titre: CleTexte, ic: Icone, cles: string[]): SectionParametres => {
      const lignes = cles.map((c) => ligne(c));
      return { id, titre, icone: ic, contenu: h("div", { class: "colonne" }, groupe(...lignes)), lignes, reinitialiser: () => p.reinitialiser(cles) };
    };
    this.ligneVerifier.append(h("label", { class: "case", for: "verifier" }, this.verifier, this.fixe(h("span", {}), "parametres.verifier")), this.delai.element, this.fixe(h("span", {}), "commun.secondes"));
    const biniTerminus = ligne(PREF_BINI_TERMINUS);
    this.controleDuree = new ControleDuree(PREF_DUREE, sourcePreference(p, PREF_DUREE));
    this.ligneDuree = ligne(PREF_DUREE, undefined, this.controleDuree.element);
    this.ligneVeille = ligne(PREF_VEILLE);
    const disposition = generique("disposition", "parametres.disposition", "layout_row_two", ["apparence.densite", "disposition.details_techniques", PREF_OBSOLETES]);
    disposition.contenu.append(this.groupeObsoletes);
    const langue = ligne("general.langue", sourcePreference(p, "general.langue"), deroulante(this.langue));
    const dev = ligne("avance.mode_developpeur");
    const majAuto = ligne("mises_a_jour.au_demarrage");
    const journalOuvert: Source = {
      lire: () => this.journalOuvert,
      ecrire: (v) => this.basculerJournal(v === true),
      defaut: false,
      abonner: (f) => {
        this.surJournalBascule = f;
        return () => (this.surJournalBascule = null);
      },
    };
    const lignesJournal = [ligne("journal.ouvert", journalOuvert), ligne("journal.detail_octets"), ligne("journal.lignes_max")];
    const connexion = h(
      "div",
      { class: "colonne" },
      this.carteVerifiee,
      h(
        "div",
        { class: "groupe-parametres" },
        h(
          "div",
          { class: "grille" },
          libelle("port", "parametres.port"),
          h("div", { class: "ligne serree" }, deroulante(this.port, "espace"), this.btPorts),
          this.descriptionPort,
          libelle("baud", "parametres.vitesse"),
          h("div", { class: "ligne serree" }, deroulante(this.baud), deroulante(this.format)),
          this.fixe(h("span", { class: "haut" }), "parametres.liaison"),
          h(
            "div",
            { class: "colonne", role: "radiogroup" },
            h("label", { class: "case", for: "liaison-envoi" }, this.liaisons.envoi_seul, this.fixe(h("span", {}), "liaison.envoi_seul")),
            h("label", { class: "case", for: "liaison-relecture" }, this.liaisons.relecture, this.fixe(h("span", {}), "liaison.relecture")),
          ),
          libelle("adresse", "parametres.adresse"),
          h("div", {}, this.adresse.element),
          h("span", {}),
          h("label", { class: "case", for: "rts" }, this.rts, this.fixe(h("span", {}), "parametres.rts")),
        ),
      ),
      h(
        "div",
        { class: "groupe-parametres" },
        this.fixe(h("h3", {}), "parametres.affichage"),
        h(
          "div",
          { class: "colonne" },
          this.ligneVerifier,
          h(
            "div",
            { class: "colonne serree" },
            this.fixe(h("label", { class: "case", for: "maintenir" }, this.maintenir, this.fixe(h("span", {}), "parametres.maintenir")), "parametres.maintenir_aide", "title"),
            this.fixe(h("p", { class: "legende secondaire", id: "maintenir-effet" }), "parametres.maintenir_effet"),
          ),
        ),
        this.ligneDuree.element,
        this.ligneVeille.element,
      ),
      h("div", { class: "groupe-parametres" }, this.fixe(h("h3", {}), "parametres.maintenance"), h("div", { class: "ligne" }, this.btReinit, this.btChercher)),
    );
    return [
      {
        id: "general",
        icone: "settings",
        titre: "parametres.general",
        contenu: h("div", { class: "colonne" }, groupe(langue), this.groupeAssistant()),
        lignes: [langue],
        reinitialiser: () => p.reinitialiser(["general.langue"]),
      },
      {
        id: "panneau",
        icone: "location",
        titre: "panneau.titre",
        contenu: h("div", { class: "colonne" }, h("div", { class: "groupe-parametres" }, this.choixTableau.element), groupe(biniTerminus)),
        lignes: [biniTerminus],
        reinitialiser: () => p.reinitialiser([PREF_BINI_TERMINUS, PREF_MOTS_VOIE]),
        infoReinit: "info.param.section_panneau",
        montree: () => void this.choixTableau.ouvrir(),
      },
      { id: "connexion", titre: "parametres.connexion", icone: "plug_connected", contenu: connexion, lignes: [this.ligneDuree, this.ligneVeille] },
      {
        id: "apparence",
        icone: "paint_brush",
        titre: "apparence.titre",
        contenu: this.pageApparence.element,
        reinitialiser: () => this.pageApparence.reinitialiser(),
        montree: () => this.pageApparence.ouvrir(),
        cachee: () => this.pageApparence.fermer(),
      },
      generique("accessibilite", "parametres.accessibilite", "accessibility", ["apparence.taille_texte", "apparence.animations", "apparence.contraste_bordures"]),
      disposition,
      {
        id: "journal",
        icone: "document_text",
        titre: "parametres.journal",
        contenu: h("div", { class: "colonne" }, groupe(...lignesJournal)),
        lignes: lignesJournal,
        reinitialiser: () => p.reinitialiser(["journal.detail_octets", "journal.lignes_max"]),
      },
      {
        id: "mises_a_jour",
        titre: "parametres.mises_a_jour",
        icone: "arrow_sync",
        contenu: h("div", { class: "colonne" }, this.maj.carte, groupe(majAuto)),
        lignes: [majAuto],
        reinitialiser: () => p.reinitialiser(["mises_a_jour.au_demarrage"]),
      },
      { id: "confidentialite", titre: "parametres.confidentialite", icone: "shield_checkmark", contenu: h("div", { class: "colonne" }, h("div", { class: "groupe-parametres" }, this.confidentialite)) },
      {
        id: "avance",
        titre: "parametres.avance",
        icone: "wrench",
        contenu: h("div", { class: "colonne" }, groupe(dev), this.groupeTransfert(), this.groupeSimulateur()),
        lignes: [dev],
        reinitialiser: () => p.reinitialiser(["avance.mode_developpeur"]),
      },
      { id: "apropos", titre: "parametres.apropos", icone: "info", contenu: this.apropos },
    ];
  }

  /** À propos : version (une source : Cargo.toml), build, Windows, WebView2,
   *  mises à jour (renvoi à leur section), diagnostic. */
  private majApropos(): void {
    const d = this.d;
    const b = d.build;
    const build = !b.empreinte ? t("apropos.build_inconnu") : t(b.modifie ? "apropos.build_modifie" : "apropos.build", { empreinte: b.empreinte, date: b.date });
    this.apropos.replaceChildren(
      h(
        "div",
        { class: "groupe-parametres" },
        h("h3", {}, "FLAPFLAP"),
        h("p", {}, t("apropos.description")),
        h("p", { class: "selectionnable" }, t("apropos.version", { version: d.version })),
        h("p", { class: "secondaire selectionnable" }, build),
        ...(d.windows ? [h("p", { class: "secondaire selectionnable" }, t("apropos.windows", { version: d.windows }))] : []),
        ...(d.webview ? [h("p", { class: "secondaire selectionnable" }, t("apropos.webview", { version: d.webview }))] : []),
        h("p", { class: "secondaire" }, t("apropos.horaire")),
        h("p", { class: "secondaire" }, t("apropos.mises_a_jour")),
      ),
      this.groupeLicences(),
      h(
        "div",
        { class: "groupe-parametres" },
        h("h3", {}, t("diagnostic.titre")),
        h("p", { class: "legende secondaire" }, t("diagnostic.aide")),
        h("div", { class: "ligne" }, info(h("button", { type: "button", class: "bouton", onclick: () => void this.exporterDiagnostic() }, icone("arrow_download"), t("diagnostic.exporter")), "info.diagnostic")),
      ),
    );
  }

  /** Préférences jointes au diagnostic, avec le tableau d'aujourd'hui : le Rust
   *  l'enregistre lui-même, les préférences d'ici gardent celui du lancement. */
  private prefsDuDiagnostic(): Record<string, unknown> {
    const prefs = this.prefs.tout();
    const { id, gare, voie, type, textes, bloque } = panneau().vue;
    const [section = "", cle = ""] = (this.d.simulateur ? PREF_PANNEAU_SIMULATEUR : PREF_PANNEAU).split(".");
    if (!bloque) (prefs[section] as Record<string, unknown>)[cle] = { id, gare, voie, type, textes } satisfies ChoixPanneau;
    return prefs;
  }

  private async exporterDiagnostic(): Promise<void> {
    try {
      const lignes = this.journal.contenu().split("\n").filter((l) => l.length > 0);
      const chemin = await api.exporterDiagnostic(lignes, this.prefsDuDiagnostic(), this.reglagesActuels(), langue(), "flapflap-diagnostic.txt", t("diagnostic.exporter_titre"), t("diagnostic.filtre"));
      if (chemin) this.parametres.signaler(t("diagnostic.exporte", { chemin }));
    } catch (e) {
      this.parametres.signaler(texteErreur(e));
    }
  }

  /** Avancé : exporter / importer tous les paramètres (fichier JSON). */
  /** À propos > Licences tierces, dans la visionneuse. */
  private groupeLicences(): HTMLElement {
    const bouton = h("button", { type: "button", class: "bouton", "data-document": "licences", onclick: () => ouvrirDocument(t("licences.titre"), this.licencesTierces()) }, icone("document_text"), h("span", {}, t("licences.titre")));
    info(bouton, "info.licences");
    return h("div", { class: "groupe-parametres" }, h("h3", {}, t("licences.titre")), h("p", { class: "legende secondaire" }, t("licences.aide")), h("div", { class: "ligne" }, bouton));
  }

  /** Licences tierces : trois fichiers générés (outils/generer_licences.py),
   *  chargés à la demande. */
  private async licencesTierces(): Promise<HTMLElement> {
    const textes = await Promise.all(LICENCES.map((l) => texteLicences(l)));
    return h(
      "div",
      { class: "document-texte licences-corps" },
      h("p", { class: "secondaire" }, t("licences.aide")),
      ...LICENCES.flatMap((l, i) => [h("h3", {}, t(`licences.${l}`)), h("pre", { class: "licences selectionnable" }, textes[i] ?? "")]),
    );
  }

  /** Général : relancer l'assistant de démarrage. */
  private groupeAssistant(): HTMLElement {
    const bouton = h("button", { type: "button", class: "bouton", onclick: () => this.ouvrirAssistant() }, this.fixe(h("span", {}), "assistant.relancer"));
    info(bouton, "info.assistant.relancer");
    return h("div", { class: "groupe-parametres" }, this.fixe(h("h3", {}), "assistant.titre"), this.fixe(h("p", { class: "legende secondaire" }), "assistant.relancer.aide"), h("div", { class: "ligne" }, bouton));
  }

  /** Avancé : redémarrer avec le matériel simulé, ou revenir au vrai matériel. */
  private groupeSimulateur(): HTMLElement {
    const sim = this.d.simulateur;
    const bouton = h(
      "button",
      { type: "button", class: "bouton", "data-relance": "", onclick: () => void this.relancer(!sim), disabled: this.d.capture !== null },
      icone("arrow_clockwise"),
      this.fixe(h("span", {}), sim ? "simulateur.relancer.vers_materiel" : "simulateur.relancer.vers_simulateur"),
    );
    info(bouton, sim ? "info.vers_materiel" : "info.vers_simulateur");
    return h(
      "div",
      { class: "groupe-parametres" },
      this.fixe(h("h3", {}), "simulateur.relancer.titre"),
      this.fixe(h("p", { class: "legende secondaire" }), sim ? "simulateur.relancer.aide_sim" : "simulateur.relancer.aide"),
      h("div", { class: "ligne" }, bouton),
    );
  }

  private groupeTransfert(): HTMLElement {
    const titre = this.fixe(h("h3", {}), "parametres.transfert");
    const aide = this.fixe(h("p", { class: "legende secondaire" }), "parametres.transfert.aide");
    const exporter = h("button", { type: "button", class: "bouton", onclick: () => void this.exporterParametres() }, icone("arrow_download"), this.fixe(h("span", {}), "parametres.exporter"));
    const importer = h("button", { type: "button", class: "bouton", onclick: () => void this.importerParametres() }, icone("arrow_upload"), this.fixe(h("span", {}), "parametres.importer"));
    info(exporter, "info.param.exporter");
    info(importer, "info.param.importer");
    return h("div", { class: "groupe-parametres" }, titre, aide, h("div", { class: "ligne" }, exporter, importer));
  }

  private async exporterParametres(): Promise<void> {
    try {
      const chemin = await api.exporterParametres(this.prefs.tout(), this.reglagesActuels(), "flapflap-parametres.json", t("parametres.exporter_titre"), t("parametres.filtre"));
      if (chemin) this.parametres.signaler(t("parametres.exporte", { chemin }));
    } catch (e) {
      this.parametres.signaler(texteErreur(e));
    }
  }

  /** Import tout ou rien : préférences remplacées, réglages appliqués sauf le
   *  port et la composition (propres à ce PC), puis enregistrés. */
  private async importerParametres(): Promise<void> {
    let r;
    try {
      r = await api.importerParametres(t("parametres.importer_titre"), t("parametres.filtre"));
    } catch (e) {
      this.parametres.signaler(texteErreur(e));
      return;
    }
    if (r.resultat === "annule") return;
    if (r.resultat === "refus") {
      this.parametres.signaler(`${t("parametres.import_refuse")} ${r.erreurs.map(traduireMessage).join(" ")}`);
      return;
    }
    const lire = (cle: string) => cle.split(".").reduce<unknown>((acc, k) => (acc as Record<string, unknown> | undefined)?.[k], r.preferences);
    for (const cle of this.prefs.cles().filter(estReglage)) {
      const v = lire(cle);
      if (v !== undefined) this.prefs.set(cle, structuredClone(v));
    }
    const g = r.reglages;
    this.liaisons[g.liaison].checked = true;
    this.changerLiaison(false);
    this.adresse.definir(g.adresse);
    this.adresseChangee();
    this.delai.definir(g.delai_verif);
    this.maintenir.checked = g.maintenir;
    this.pousserParametres();
    this.majVeille();
    if (this.theme.value !== g.theme) void this.choisirTheme(g.theme);
    this.basculerJournal(g.journal_ouvert);
    this.planifierSauvegarde();
    this.majResume();
    this.parametres.signaler(t("parametres.importe"));
  }

  /** Section Confidentialité : ce qui est enregistré, et où. Deux accès à
   *  Internet, dits dans l'introduction : la recherche de mise à jour, et
   *  l'horaire après un clic sur « Comme en gare ». */
  private majConfidentialite(): void {
    const chemin = (cle: CleTexte, c: string) => h("p", { class: "selectionnable" }, t(cle, { chemin: c }));
    this.confidentialite.replaceChildren(
      h("p", {}, t("confidentialite.intro")),
      chemin("confidentialite.reglages", this.d.chemin_reglages),
      chemin("confidentialite.preferences", this.d.chemin_preferences),
      chemin("confidentialite.protocole", this.d.chemin_protocole),
      h("p", { class: "secondaire" }, t("confidentialite.modules")),
      chemin("confidentialite.panneaux", this.d.chemin_panneaux),
      h("p", { class: "secondaire" }, t("confidentialite.journal")),
      h(
        "div",
        { class: "ligne" },
        info(h("button", { type: "button", class: "bouton", onclick: () => void api.ouvrirDossierPalinc().catch((e) => this.log(messageErreur(e), "erreur")) }, icone("folder_open"), t("confidentialite.ouvrir")), "info.ouvrir_dossier"),
      ),
    );
  }

  /** Valeurs vérifiées sur le tableau (C14) : rappel, écart, retour. Profil
   *  de la cible courante (tables Python) : la vue Modules compare au bus. */
  private majVerifie(): void {
    const cible = this.etat.cible ?? this.cibleVue();
    const [bauds, format] = profil(cible);
    const ecarts: string[] = [];
    if (this.baud.value !== bauds) ecarts.push(t("verifie.vitesse", { valeur: this.baud.value }));
    if (this.format.value !== format) ecarts.push(t("verifie.format", { valeur: this.format.value }));
    if (cible === "tableau") {
      if (this.adresse.valeur() !== K.adresse_defaut) ecarts.push(t("verifie.adresse", { valeur: String(this.adresse.valeur()).padStart(3, "0") }));
      if (this.rts.checked) ecarts.push(t("verifie.rts"));
      if (this.delai.valeur() !== K.delai_verif_s) ecarts.push(t("verifie.delai", { valeur: this.delai.valeur() }));
    }
    const [bt, ft] = T.profils.tableau;
    const [bm, fm] = T.profils.modules;
    const contenu: Node[] = [
      h("h3", {}, t("verifie.titre")),
      h("p", {}, t("verifie.tableau", { bauds: bt, format: ft, adresse: String(K.adresse_defaut).padStart(3, "0") })),
      h("p", {}, t("verifie.modules", { bauds: bm, format: fm })),
      h("p", { class: "secondaire" }, t("verifie.delais", { delai: K.delai_verif_s, renvoi: K.intervalle_renvoi_s, maintien: K.intervalle_maintien_s, essais: K.essais_question })),
    ];
    if (!ecarts.length) contenu.push(h("p", { class: "message", "data-niveau": "succes" }, icone("checkmark_circle", undefined, true), h("span", {}, t("verifie.conforme"))));
    else {
      const verrouille = this.baud.disabled && (this.baud.value !== bauds || this.format.value !== format);
      contenu.push(
        h("p", { class: "message", "data-niveau": "alerte" }, icone("warning", undefined, true), h("span", {}, t("verifie.ecart", { liste: ecarts.join(", ") }))),
        h(
          "div",
          { class: "ligne" },
          info(h("button", { type: "button", class: "bouton", onclick: () => this.revenirAuxValeursVerifiees() }, t("verifie.revenir")), "info.verifie_revenir"),
          ...(verrouille ? [h("span", { class: "secondaire legende" }, t("verifie.connecte"))] : []),
        ),
      );
    }
    this.carteVerifiee.replaceChildren(...contenu);
  }

  /** Remet les valeurs vérifiées dans les contrôles modifiables (port
   *  connecté : vitesse et format restent, la carte le dit). */
  private revenirAuxValeursVerifiees(): void {
    const cible = this.etat.cible ?? this.cibleVue();
    const [bauds, format] = profil(cible);
    if (!this.baud.disabled) this.baud.value = bauds;
    if (!this.format.disabled) this.format.value = format;
    if (cible === "tableau") {
      if (!this.rts.disabled) this.rts.checked = false;
      if (this.adresse.valeur() !== K.adresse_defaut) {
        this.adresse.definir(K.adresse_defaut);
        this.adresseChangee();
      }
      this.delai.definir(K.delai_verif_s);
      this.pousserParametres();
      this.planifierSauvegarde();
    }
    this.majResume();
  }

  /** Remet les préférences, le mode et le journal de l'ouverture de la page.
   *  Ni la gare, ni les palettes marquées à la main, ni la connexion : les
   *  textes le disent (`info.param.annuler`, `parametres.annule`). */
  private annulerParametres(): void {
    const s = this.instantane;
    if (!s) return;
    for (const cle of this.prefs.cles().filter(estReglage)) {
      const v = cle.split(".").reduce<unknown>((acc, k) => (acc as Record<string, unknown> | undefined)?.[k], s.prefs);
      if (v !== undefined) this.prefs.set(cle, structuredClone(v));
    }
    if (this.theme.value !== s.theme) void this.choisirTheme(s.theme);
    if (this.journalOuvert !== s.journal) this.basculerJournal(s.journal);
    this.parametres.signaler(t("parametres.annule"));
  }

  /** Tout réinitialiser (confirmation) : toutes les préférences sauf les jeux
   *  personnalisés, et le mode « Système » (seule clé de reglages.json touchée). */
  private async toutReinitialiser(): Promise<void> {
    const ok = await confirmer({
      titre: t("parametres.confirmer.titre"),
      message: t("parametres.confirmer.message"),
      action: t("parametres.tout_reinitialiser"),
      info: "info.confirmer.reinitialiser",
      danger: true,
    });
    if (!ok) return;
    this.prefs.reinitialiser(clesAReinitialiser(this.prefs.cles()));
    // recherche automatique revenue à « oui » : la question sera reposée
    // au prochain démarrage, avant toute requête
    this.prefs.set("mises_a_jour.choix_fait", false);
    if (this.theme.value !== "system") void this.choisirTheme("system");
    this.parametres.signaler(t("parametres.reinitialise"));
  }

  /** Textes fixes (au démarrage, puis au changement de langue au lot 3). */
  traduire(): void {
    this.nommerPage();
    for (const { el, cle, attribut } of this.textes) {
      if (attribut) el.setAttribute(attribut, t(cle));
      else el.textContent = t(cle);
    }
    this.btParametres.setAttribute("aria-label", t("entete.parametres"));
    this.badge.textContent = t("simulateur.badge");
    this.badge.title = t("simulateur.info");
    this.activite.title = t("etat.occupe");
    this.btPorts.setAttribute("aria-label", t("ports.actualiser"));
    this.baud.setAttribute("aria-label", t("parametres.bauds"));
    this.format.setAttribute("aria-label", t("parametres.format"));
    this.delai.input.setAttribute("aria-label", t("parametres.delai"));
    this.adresse.traduire();
    this.delai.traduire();
    this.controleDuree.traduire();
    this.btReinit.textContent = t("parametres.reinitialiser");
    this.aide.setAttribute("aria-label", t("aide.titre"));
    this.btAide.setAttribute("aria-label", t("aide.titre"));
    this.parametres.traduire();
    this.remplirLangues();
    this.majConfidentialite();
    this.majApropos();
    this.rendreStatut();
    this.montrerAlertes(this.alertesCourantes);
    this.vues.renommer({ affichage: t("vue.affichage"), modules: t("vue.modules") });
    this.vues.element.setAttribute("aria-label", t("vue.choix"));
    this.basculerJournal(this.journalOuvert);
    this.journal.traduire();
    this.liste.traduire();
    this.affichage.traduire();
    this.modules.traduire();
    this.choixTableau.traduire();
    this.majObsoletes();
    this.majRaccourcis();
    this.assistant.traduire();
    this.maj.traduire();
    this.majResume();
    this.majBoutons();
    retraduireInfos();
    retraduireInfos(this.parametres.element);
  }

  // ================================================================== démarrage
  async initialiser(): Promise<void> {
    const r = this.d.reglages;
    this.modules.definirChemin(this.d.chemin_protocole);
    this.liaisons[r.liaison].checked = true;
    this.adresse.definir(r.adresse);
    this.delai.definir(r.delai_verif);
    this.maintenir.checked = r.maintenir;
    this.majVeille();
    this.theme.value = r.theme;
    this.basculerJournal(r.journal_ouvert);
    this.reprendreComposition();
    await Promise.all([
      api.surJournal((l) => this.log(l.message, l.niveau, l.heure)),
      api.surEtat((e) => this.majEtat(e)),
      api.surAlertes((a) => this.montrerAlertes(a)),
      api.surRelu((p) => this.affichage.mettreAJourRelu(p)),
      api.surEnvoye((e) => this.affichage.definirEnvoi(e)),
      api.surGare((e) => this.definirGare(e)),
      api.surProgression((a) => this.modules.definirProgression(a)),
      api.surMajProgression((p) => this.maj.progression(p)),
      api.surFermeture(() => void this.fermer()),
    ]);
    for (const e of this.d.erreurs_reglages) this.log(m("reglages.erreur", { chemin: this.d.chemin_reglages, erreur: e }), "alerte");
    for (const x of this.d.erreurs_preferences) this.log(m("preferences.erreur", { chemin: this.d.chemin_preferences, erreur: x }), "alerte");
    for (const x of this.d.erreurs_panneaux) this.log(x, "alerte");
    const { bloque } = panneau().vue;
    if (bloque) {
      this.log(bloque, "erreur");
      // dit en entier à la place de l'aperçu, avec son bouton : pas deux fois
      this.effacerStatut();
    }
    void api.surAccent((a) => {
      this.accentSysteme = a;
      this.appliquerApparence();
      this.pageApparence.rafraichir();
    });
    this.appliquerDetailOctets();
    this.majEtat(await api.etatService());
    this.definirGare(await api.gareEtat()); // page rechargée pendant un suivi
    this.montrerVue("affichage"); // au démarrage : toujours Affichage
    if (this.etat.connecte) this.appliquerProfil(); // page rechargée : `montrerVue` ne le fait que déconnecté
    this.changerLiaison(false);
    await this.composer();
    await this.rafraichirPorts(r.port);
    this.pret = true;
    // vrai matériel seulement (ports déjà listés) : premier lancement (aucun
    // port enregistré, assistant jamais terminé ni passé) : assistant
    if (!this.d.simulateur && !this.d.capture && !r.port && !this.prefs.get<boolean>("general.assistant_fait")) this.ouvrirAssistant();
    // sinon tout de suite ; avec l'assistant, à sa fermeture
    else void this.maj.auDemarrage();
  }

  // ================================================================== journal, statut
  log(texte: Texte, niveau: Niveau = "info", heure = heureLocale()): void {
    this.espionJournal?.(texte);
    this.journal.ajouter(heure, texte, niveau);
    if (pourStatut(rendre(texte), niveau)) {
      this.statutTexte = texte;
      this.statutNiveau = niveau;
      this.rendreStatut();
    }
  }

  /** Barre d'état : première ligne du dernier message, dans la langue courante. */
  private rendreStatut(): void {
    // première phrase seulement (K4) ; le message entier en info-bulle et au journal
    const premiere = (rendre(this.statutTexte).split("\n")[0] ?? "").trim();
    this.statut.textContent = premierePhrase(premiere);
    this.statut.title = premiere;
    this.statut.className = `statut${this.statutNiveau === "info" ? "" : ` ${this.statutNiveau}`}`;
    this.majAction();
  }

  /** Alertes du tableau : en rouge dans la barre d'état (clic : journal). */
  montrerAlertes(alertes: Texte[]): void {
    const nouvelles = alertes.map(rendre).join("\n") !== this.alertesCourantes.map(rendre).join("\n");
    this.alertesCourantes = alertes;
    const textes = alertes.map(rendre);
    // annoncée une fois par nouvel ensemble d'alertes (pas à chaque relecture)
    if (nouvelles) this.annonceAlerte.textContent = textes.length ? t("etat.alerte", { texte: textes[0] ?? "" }) : "";
    if (textes.length) {
      const plus = textes.length > 1 ? ` (+${textes.length - 1})` : "";
      this.alerte.replaceChildren(icone("warning", undefined, true), h("span", {}, t("etat.alerte", { texte: resumeAlerte(textes[0] ?? "") }) + plus));
      redecrire(this.alerte);
      this.alerte.hidden = false;
      this.statut.hidden = true;
    } else {
      this.alerte.hidden = true;
      this.statut.hidden = false;
    }
    this.majAction();
  }

  /** Bouton d'action de la barre d'état : celle du message affiché (alerte
   *  du tableau d'abord), seulement si elle est possible maintenant. */
  private majAction(): void {
    const e = this.etat;
    let a = actionStatut(this.alertesCourantes.length ? this.alertesCourantes[0] : this.statutTexte);
    if (a === "reconnecter" && (e.connecte || e.occupe || !this.portChoisi())) a = null;
    if (a === "actualiser_ports" && e.connecte) a = null; // liste des ports figée connecté
    this.actionCourante = a;
    this.btAction.hidden = a === null;
    if (a) {
      this.btAction.textContent = t(`action.${a}`);
      redecrire(this.btAction);
    }
  }

  private executerAction(): void {
    switch (this.actionCourante) {
      case "actualiser_ports":
        void this.rafraichirPorts();
        break;
      case "connexion":
        this.ouvrirParametres("connexion");
        break;
      case "panneau":
        this.ouvrirParametres("panneau");
        break;
      case "reconnecter":
        void this.basculerConnexion();
        break;
      case "aide":
        if (calqueOuvert() !== this.aide) this.basculerAide();
        break;
      case null:
        break;
    }
  }

  basculerJournal(ouvrir?: boolean): void {
    this.journalOuvert = ouvrir ?? !this.journalOuvert;
    this.surJournalBascule?.();
    this.journal.element.hidden = !this.journalOuvert;
    this.racine.classList.toggle("journal-ouvert", this.journalOuvert);
    this.btJournal.replaceChildren(icone(this.journalOuvert ? "chevron_down" : "chevron_right", undefined, true), t("journal.titre"));
    this.btJournal.setAttribute("aria-expanded", String(this.journalOuvert));
    if (this.pret) this.planifierSauvegarde();
  }

  // ================================================================== calques
  basculerParametres(): void {
    if (this.parametres.ouverte()) this.quitterParametres();
    else this.ouvrirParametres();
  }

  /** Page Paramètres, sur une section (par défaut : la dernière ouverte). */
  ouvrirParametres(section?: string): void {
    if (this.parametres.ouverte() && section !== undefined && section !== this.parametres.sectionActive()) {
      this.changerSection(section, () => this.montrerParametres(section));
    } else this.montrerParametres(section);
  }

  private montrerParametres(section?: string): void {
    fermerCalque();
    if (!this.parametres.ouverte()) this.instantane = { prefs: this.prefs.tout(), theme: this.theme.value as Theme, journal: this.journalOuvert };
    this.parametres.ouvrir(section);
    this.btParametres.setAttribute("aria-expanded", "true");
  }

  /** Une gare cliquée mais pas choisie se dit avant de changer de section. */
  private changerSection(id: string, suite: () => void): void {
    if (id === "panneau") suite();
    else this.choixTableau.quitter(suite);
  }

  /** Ferme la page, si elle est ouverte, puis `suite` ; même question. */
  private quitterParametres(suite: () => void = () => undefined): void {
    if (!this.parametres.ouverte()) return suite();
    this.choixTableau.quitter(() => {
      this.fermerParametres();
      suite();
    });
  }

  private fermerParametres(): void {
    this.parametres.fermer();
    this.btParametres.setAttribute("aria-expanded", "false");
    this.btParametres.focus();
  }

  basculerAide(): void {
    if (calqueOuvert() === this.aide) {
      fermerCalque();
      return;
    }
    const fichier = this.vue === "affichage" ? t("aide.fichier_reglages", { chemin: this.d.chemin_reglages }) : t("aide.fichier_protocole", { chemin: this.d.chemin_protocole });
    this.aide.replaceChildren(
      h("h2", {}, t(this.vue === "affichage" ? "aide.affichage.titre" : "aide.modules.titre")),
      ...paragraphes(t(this.vue === "affichage" ? "aide.affichage.texte" : "aide.modules.texte")),
      h("p", { class: "secondaire legende selectionnable" }, fichier),
      this.listeRaccourcis(),
    );
    ouvrirCalque(this.aide, this.btAide);
    const r = this.btAide.getBoundingClientRect();
    const c = this.aide.getBoundingClientRect();
    this.aide.style.left = `${Math.max(8, r.right - c.width)}px`;
    this.aide.style.top = `${Math.max(8, r.top - c.height - 8)}px`;
  }

  // ================================================================== vues
  /** Affiche une vue ; hors connexion, la liaison prend les réglages de la
   *  vue : 9600 7E1 (tableau, ou modules par le contrôleur) ou 19200 8N2
   *  (bus des modules en direct). */
  montrerVue(v: Vue): void {
    this.vue = v;
    this.vues.definir(v);
    this.affichage.element.hidden = v !== "affichage";
    this.modules.element.hidden = v !== "modules";
    if (!this.etat.connecte) this.appliquerProfil();
    this.majBoutons();
    // un tableau caché n'a pas de taille : redessiné quand il réapparaît
    if (v === "affichage") requestAnimationFrame(() => this.affichage.redessiner());
  }

  /** Cible de la vue affichée ; pour les modules, la liaison de l'étape 00. */
  private cibleVue(): Cible {
    return this.vue === "affichage" ? "tableau" : this.modules.liaisonChoisie();
  }

  private appliquerProfil(): void {
    // liaison ouverte (page rechargée) : ce qui est branché, pas la vue
    const [baud, format] = profil((this.etat.connecte && this.etat.cible) || this.cibleVue());
    this.baud.value = baud;
    this.format.value = format;
    this.majResume();
  }

  liaison(): Liaison {
    return this.liaisons.relecture.checked ? "relecture" : "envoi_seul";
  }

  envoiSeul(): boolean {
    return this.liaison() === "envoi_seul";
  }

  changerLiaison(sauver = true): void {
    this.affichage.definirRelecture(!this.envoiSeul());
    this.pousserParametres();
    this.majBoutons();
    // la vérification et la recherche d'adresse interrogent le tableau
    this.ligneVerifier.hidden = this.envoiSeul();
    this.btChercher.hidden = this.envoiSeul();
    if (sauver) this.planifierSauvegarde();
  }

  private adresseChangee(): void {
    void this.composer();
    this.pousserParametres();
    this.planifierSauvegarde();
  }

  pousserParametres(): void {
    void api.parametres({
      envoi_seul: this.envoiSeul(),
      maintenir: this.maintenir.checked,
      adresse: this.adresse.valeur(),
      duree_min: this.prefs.get<number>(PREF_DUREE),
      veille: this.prefs.get<Veille>(PREF_VEILLE),
      verification: this.verifier.checked ? this.delai.valeur() : null,
    });
    this.majResume();
  }

  /** Durée et veille : visibles seulement si elles s'appliquent. BINI impossible
   *  avec ce tableau : grisé, et la ligne dit ce qui viendra à la place. */
  private majVeille(): void {
    const maintenir = this.maintenir.checked;
    this.ligneDuree.montrer(maintenir);
    this.ligneVeille.montrer(maintenir && this.prefs.get<number>(PREF_DUREE) > 0);
    const raison = panneau().vue.raison_bini;
    this.ligneVeille.griserValeur("bini", raison ? () => rendre(raison) : null);
    this.ligneVeille.definirRemarque(!raison ? "" : this.prefs.get<Veille>(PREF_VEILLE) === "bini" ? t("veille.sans_bini", { raison: rendre(raison) }) : rendre(raison));
  }

  portChoisi(): string {
    return this.port.value;
  }

  /** Résumé de la liaison, à droite de la barre d'état. */
  private majResume(): void {
    const cible = this.etat.cible ?? this.cibleVue();
    const parties = [this.portChoisi() || t("ports.aucun_port"), `${this.baud.value} ${this.format.value}`];
    if (cible === "tableau") parties.push(t(this.envoiSeul() ? "liaison.envoi_seul" : "liaison.relecture"), t("resume.adresse", { adresse: String(this.adresse.valeur()).padStart(3, "0") }));
    else if (cible === "modules_cotapi") parties.push(t("resume.cotapi"), t("resume.adresse", { adresse: String(this.adresse.valeur()).padStart(3, "0") }));
    else parties.push(t("resume.bus"));
    this.resume.textContent = parties.join("  ·  ");
    this.majVerifie();
  }

  majEtat(e: EtatService): void {
    const deconnexion = this.etat.connecte && !e.connecte;
    // fin d'opération : un statut « en cours… » ne doit pas rester affiché (V10)
    if (this.etat.occupe && !e.occupe && /(\.\.\.|…)$/.test(this.statut.textContent ?? "")) {
      this.statutTexte = m("etat.termine");
      this.statutNiveau = "info";
      this.rendreStatut();
    }
    const suivi = suiviDeconnexion(this.etat.connecte, e, this.deconnexionDemandee, this.liaisonPerdue);
    this.deconnexionDemandee = suivi.demandee;
    this.liaisonPerdue = suivi.perdue;
    this.etat = e;
    if (deconnexion) {
      this.appliquerProfil(); // réglages de la vue affichée
      // sans liaison, le contrôleur finit par se mettre au bleu : ce qui est
      // au tableau n'est plus connu
      this.affichage.definirEnvoi(null);
    }
    this.majBoutons();
    this.assistant.etatChange();
    this.maj.etatChange();
  }

  majBoutons(): void {
    const e = this.etat;
    const tableau = e.connecte && e.cible === "tableau";
    const modules = e.connecte && e.cible !== null && e.cible !== "tableau" ? e.cible : null;
    const libre = !e.occupe;
    const a = this.affichage;
    const vue = panneau().vue;
    const introuvable: SourceInfo | null = vue.bloque ? () => (vue.bloque ? rendre(vue.bloque) : "") : null;
    const envoi: CleTexte | null = !e.connecte ? "affichage.aide_connecter" : modules ? "affichage.aide_modules" : !libre ? "etat.occupe" : null;
    for (const b of [a.btEffacer, a.btEtat, this.btReinit]) griser(b, introuvable ?? envoi);
    // le tableau montre le train suivi, pas la composition : rien à envoyer
    const suivi: CleTexte | null = a.enSuivi ? "affichage.suivi_en_cours" : null;
    griser(a.btAfficher, introuvable ?? suivi ?? envoi);
    // sans palette BINI valable, la raison du tableau passe avant la liaison
    const bini = vue.raison_bini;
    griser(a.btBini, introuvable ?? (bini ? () => rendre(bini) : envoi));
    const p = panneau();
    const [heure, minute] = [p.premier("heure"), p.premier("minute")];
    const maintenant = !!heure && !!minute && p.positionNombre(heure.cle, 0) !== null && p.positionNombre(minute.cle, 0) !== null;
    griser(a.btMaintenant, maintenant ? suivi : "info.maintenant_impossible");
    a.suivi.definirRaison(this.raisonGare());
    a.suivi.definirRaisons(this.raisonsDuTableau(maintenant));
    a.suivi.definirBini(this.prefs.get<boolean>(PREF_BINI_TERMINUS), bini);
    a.suivi.definirVeille(e.veille ?? null);
    this.majVeille();
    a.definirAide(envoi ? t(envoi) : "", tableau ? "tableau" : modules ? "modules" : null);
    this.delai.griser(this.envoiSeul() ? "relu.indisponible" : null);
    griser(this.btChercher, introuvable ?? (tableau && (libre || e.recherche === "tableau") ? null : (envoi ?? "etat.occupe")));
    this.btChercher.textContent = e.recherche === "tableau" ? t("commun.arreter") : t("parametres.chercher");
    this.modules.majBoutons(modules, libre, e.recherche === "modules", tableau);
    // l'accent marque l'action suivante : « Connecter », pas « Déconnecter » (V05)
    this.btConnecter.textContent = e.connecte ? t("liaison.deconnecter") : t("liaison.connecter");
    this.btConnecter.classList.toggle("accent", !e.connecte);
    // un tableau introuvable n'empêche jamais de se déconnecter
    griser(this.btConnecter, !libre ? "etat.occupe" : e.connecte ? null : introuvable);
    for (const w of [this.port, this.baud, this.format, this.rts]) {
      w.disabled = e.connecte;
      redecrire(w);
    }
    griser(this.btPorts, e.connecte ? "info.ports_connecte" : null);
    this.choixTableau.etatChange();
    for (const r of Object.values(this.liaisons)) r.disabled = this.vue !== "affichage";
    const etat = e.connecte ? "connecte" : this.liaisonPerdue ? "perdue" : "deconnecte";
    this.etatLiaison.dataset.etat = etat;
    this.etatLiaison.replaceChildren(
      h("span", { class: "point" }),
      e.connecte ? t("liaison.connecte", { port: e.port ?? "" }) : t(this.liaisonPerdue ? "liaison.perdue" : "liaison.deconnecte"),
    );
    this.activite.hidden = libre;
    this.modules.port.textContent = this.portChoisi() || t("ports.aucun");
    this.modules.definirControleur(this.adresse.valeur());
    this.majResume();
    this.majAction();
  }

  // ================================================================== ports
  /** Liste les ports ; garde le port choisi (ou enregistré) : s'il est absent, il
   *  reste choisi, marqué « absent », pour ne pas basculer sur un autre port. */
  async rafraichirPorts(voulu = this.portChoisi()): Promise<void> {
    let ports: InfoPort[];
    try {
      ports = await api.listerPorts();
    } catch (e) {
      this.log(messageErreur(e), "erreur");
      return;
    }
    this.ports = ports;
    const options = ports.map((p) => option(p.nom));
    const present = ports.some((p) => p.nom === voulu);
    if (voulu && !present) options.unshift(option(voulu, t("ports.absent", { port: voulu })));
    this.port.replaceChildren(...options);
    if (voulu) this.port.value = voulu;
    if (!ports.length) this.log(m("ports.aucun_detecte"), "alerte");
    else if (voulu && !present) this.log(m("ports.absent_journal", { port: voulu }), "alerte");
    this.port.dispatchEvent(new Event("change"));
  }

  // ================================================================== tableau choisi
  private creerChoixTableau(): ChoixTableau {
    return new ChoixTableau({
      mesureur: this.mesureur,
      lister: api.listerPanneaux,
      apercu: api.apercuPanneau,
      importer: (dossier) => api.importerCatalogue(t("panneau.importer_titre"), t("panneau.filtre"), dossier),
      choisir: (c) => this.choisirPanneau(c),
      choisirMot: (gare, mot) => this.choisirMot(gare, mot),
      connecte: () => this.etat.connecte,
      occupe: () => this.etat.occupe,
      adresse: () => String(this.adresse.valeur()).padStart(3, "0"),
      dossier: this.d.chemin_panneaux,
      messageErreur,
    });
  }

  /** Change de tableau (déconnecté seulement : le Rust refuse sinon). Le Rust
   *  enregistre lui-même le choix avant de répondre : un échec d'affichage ne
   *  ramène donc pas l'ancien tableau au lancement suivant. */
  async choisirPanneau(choix: ChoixPanneau): Promise<void> {
    this.retenirComposition();
    const vue = await api.choisirPanneau(choix);
    const suivait = this.affichage.suivi.etat.actif;
    this.appliquerPanneau(vue);
    try {
      // le Rust arrête l'ancien suivi à son prochain pas ; ne pas l'attendre
      this.definirGare(await (suivait ? api.gareArreter() : api.gareEtat()));
    } catch (e) {
      this.log(messageErreur(e), "alerte");
    }
  }

  /** Mot de la plaque de voie, pour toute la gare ; null : l'automatique. */
  private choisirMot(gare: string, mot: string | null): void {
    const autres = Object.entries(this.prefs.get<Record<string, string>>(PREF_MOTS_VOIE)).filter(([g]) => g !== gare);
    this.retenir(PREF_MOTS_VOIE, Object.fromEntries(mot === null ? autres : [...autres.slice(1 - TABLEAUX_RETENUS), [gare, mot]]));
  }

  /** Les dessins suivent ; rien n'est envoyé au tableau. */
  private motsVoieChanges(): void {
    definirMotsVoie(this.prefs.get(PREF_MOTS_VOIE));
    this.affichage.redessiner();
    this.choixTableau.motChange();
  }

  /** Enregistre une valeur ; refusée, elle ne se perd pas en silence. */
  private retenir(cle: string, valeur: unknown): void {
    if (!this.prefs.set(cle, valeur)) this.log(m("preferences.refusee", { cle }), "alerte");
  }

  /** Listes, relecture et composition passent à ce tableau. */
  private appliquerPanneau(vue: PanneauVue): void {
    fermerCalque();
    changerPanneau(vue);
    this.nommerPage();
    this.affichage.changerPanneau();
    this.modules.changerPanneau();
    this.reprendreComposition();
    this.majObsoletes();
    this.majBoutons();
    void this.composer();
  }

  /** Nom de la page, dit par les lecteurs d'écran (le titre de la fenêtre
   *  vient du Rust). */
  private nommerPage(): void {
    const p = panneau();
    document.title = p.vue.bloque ? t("fenetre.titre_sans_tableau") : `FLAPFLAP — ${p.nom()}`;
  }

  /** Garde la composition du tableau courant : celle de Sierre pour
   *  reglages.json, les autres dans les préférences. */
  private retenirComposition(): void {
    const { vue, estSierre } = panneau();
    if (vue.bloque) return;
    const c = this.affichage.compositionEnregistree();
    if (!c) return;
    if (estSierre) this.compositionSierre = c;
    else {
      const toutes = Object.entries(this.prefs.get<Record<string, unknown>>(PREF_COMPOSITIONS)).filter(([id]) => id !== vue.id);
      this.retenir(PREF_COMPOSITIONS, Object.fromEntries([...toutes.slice(1 - TABLEAUX_RETENUS), [vue.id, c]]));
    }
  }

  private reprendreComposition(): void {
    const { vue, estSierre } = panneau();
    const autres = this.prefs.get<Record<string, Reglages["composition"]>>(PREF_COMPOSITIONS);
    this.affichage.definirComposition((estSierre ? this.compositionSierre : autres[vue.id]) ?? {});
  }

  /** Ordre des modules ou nombre de palettes supposé : accord demandé avant le
   *  premier envoi. Sans liaison (« Comme en gare » en aperçu), rien ne part :
   *  la question le dit. */
  private async ordreAccepte(): Promise<boolean> {
    const vue = panneau().vue;
    if (vue.ordre_confirme) return true;
    if (this.questionOuverte) return false;
    const params = { type_panneau: vue.type };
    const envoie = this.etat.connecte && this.etat.cible === "tableau";
    const message = vue.ordre_prouve ? [t("panneau.ordre.message_nombre", params)] : [t("panneau.ordre.message", params), t("panneau.ordre.positions")];
    if (!envoie) message.push(t("panneau.ordre.plus_tard"));
    this.questionOuverte = true;
    const ok = await confirmer({
      titre: t(vue.ordre_prouve ? "panneau.ordre.titre_nombre" : "panneau.ordre.titre"),
      message: message.join("\n\n"),
      action: t(envoie ? "panneau.ordre.confirmer" : "panneau.ordre.accepter"),
      info: envoie ? "info.confirmer.ordre" : "info.accepter.ordre",
    });
    this.questionOuverte = false;
    if (!ok) return false;
    try {
      await api.confirmerOrdre();
    } catch (e) {
      // sans cet accord, le Rust refuse l'envoi
      this.log(messageErreur(e), "erreur");
      return false;
    }
    vue.ordre_confirme = true;
    const l = this.prefs.get<string[]>(PREF_ORDRES_CONFIRMES).filter((cle) => cle !== vue.cle_ordre);
    this.retenir(PREF_ORDRES_CONFIRMES, [...l.slice(1 - TABLEAUX_RETENUS), vue.cle_ordre]);
    return true;
  }

  // ------------------------------------------------ palettes obsolètes à la main
  /** Case « obsolète » d'une palette : inverse son état. Une palette déjà
   *  changée à la main revient à l'état d'origine. N'envoie rien au tableau,
   *  sauf pendant « Comme en gare » : le Rust recompose le train affiché. */
  async changerObsolete(cle: string, position: number): Promise<void> {
    const p = panneau();
    const nouvel = p.obsoletePerso(cle, position) !== null ? null : !p.obsolete(cle, position);
    try {
      this.obsoletesChangees(await api.definirObsolete(cle, position, nouvel));
    } catch (e) {
      this.log(messageErreur(e), "erreur");
    }
  }

  async retablirObsoletes(): Promise<void> {
    try {
      this.obsoletesChangees(await api.retablirObsoletes());
    } catch (e) {
      this.log(messageErreur(e), "erreur");
    }
  }

  private obsoletesChangees(vue: PanneauVue): void {
    changerPanneau(vue);
    const tous = Object.entries(this.prefs.get<Record<string, unknown>>(PREF_OBSOLETES_PERSO)).filter(([id]) => id !== vue.id);
    const perso = vue.obsoletes_perso;
    this.retenir(PREF_OBSOLETES_PERSO, Object.fromEntries(Object.keys(perso).length ? [...tous.slice(1 - TABLEAUX_RETENUS), [vue.id, perso]] : tous));
    this.affichage.rafraichirSelecteurs();
    this.majObsoletes();
    this.majBoutons(); // BINI n'emploie jamais une palette obsolète
  }

  /** Paramètres > Disposition : palettes changées à la main, s'il y en a. */
  private majObsoletes(): void {
    const n = panneau().changees;
    this.groupeObsoletes.hidden = n === 0;
    this.groupeObsoletes.toggleAttribute("data-absent", n === 0);
    if (!n) return this.groupeObsoletes.replaceChildren();
    const bouton = h("button", { type: "button", class: "bouton", onclick: () => void this.retablirObsoletes() }, icone("arrow_reset"), t("obsoletes.retablir"));
    this.groupeObsoletes.replaceChildren(
      h("h3", {}, t("obsoletes.titre")),
      h("p", {}, t("obsoletes.changees", { n, panneau: panneau().nom() })),
      h("div", { class: "ligne" }, info(bouton, "info.obsoletes_retablir")),
    );
  }

  // ================================================================== Comme en gare
  /** Pourquoi le suivi est impossible avec ce tableau (null : possible). */
  private raisonGare(): SourceInfo | null {
    const v = panneau().vue;
    const bloque = v.bloque;
    if (bloque) return () => rendre(bloque);
    if (!v.textes) return "gare.erreur.sans_textes";
    if (v.id_api === null) return "gare.erreur.sans_api";
    return v.voie ? null : "gare.erreur.sans_voie";
  }

  /** Pourquoi des boutons restent grisés avec ce tableau, connecté ou non. Un
   *  tableau introuvable le dit déjà à la place de toute la vue. */
  private raisonsDuTableau(heureConnue: boolean): string[] {
    const v = panneau().vue;
    if (v.bloque) return [];
    if (!v.textes) return [t("affichage.sans_textes")];
    const gare = this.raisonGare();
    return [
      ...(v.raison_bini ? [rendre(v.raison_bini)] : []),
      ...(gare ? [typeof gare === "function" ? gare() : t(gare)] : []),
      ...(heureConnue || !v.modules.some((x) => x.fonction === "heure") ? [] : [t("info.maintenant_impossible")]),
    ];
  }

  /** Suivi en aperçu : ouvrir le port du tableau envoie aussitôt son train. */
  private trainALaConnexion(): boolean {
    return this.affichage.suivi.etat.actif && this.cibleVue() === "tableau";
  }

  /** Démarre ou arrête. Le bandeau suit l'événement `gare`, jamais la réponse
   *  de la commande : le Rust arrête aussi le suivi de lui-même (envoi à la
   *  main, déconnexion, mise à jour). */
  async basculerGare(): Promise<void> {
    try {
      if (this.affichage.suivi.etat.actif) {
        await api.gareArreter();
        return;
      }
      const voie = panneau().vue.voie;
      if (!voie || !(await this.ordreAccepte())) return;
      await api.gareDemarrer(voie, this.prefs.get<boolean>(PREF_BINI_TERMINUS));
    } catch (e) {
      this.log(messageErreur(e), "alerte");
    }
  }

  /** `e` peut être incomplet : tout champ absent vaut « arrêté ». */
  definirGare(e: Partial<EtatGare>): void {
    const a = this.affichage;
    const [enSuivi, montrees] = [a.enSuivi, JSON.stringify(a.montrees())];
    a.definirGare({ ...GARE_ARRETEE, ...e });
    if (a.enSuivi !== enSuivi) {
      // liste ouverte juste avant le début du suivi : sa case ne s'ouvre plus
      if (a.enSuivi && this.liste.ouvert()) fermerCalque();
      this.majBoutons();
    }
    // la trame des détails techniques est celle de ce que montre le tableau
    if (JSON.stringify(a.montrees()) !== montrees) void this.composer();
    redecrire(this.btConnecter);
    redecrire(this.btAction);
  }

  private biniTerminusChange(): void {
    const actif = this.prefs.get<boolean>(PREF_BINI_TERMINUS);
    this.affichage.suivi.definirBini(actif, panneau().vue.raison_bini);
    if (!this.affichage.suivi.etat.actif) return;
    api.gareRegler(actif).catch((e: unknown) => this.log(messageErreur(e), "alerte"));
  }

  // ================================================================== actions
  /** Une opération série : erreurs déjà écrites au journal par le Rust. */
  operation<R>(p: Promise<R>): Promise<R | undefined> {
    return p.catch(() => undefined);
  }

  /** Une action à la fois : un deuxième clic avant la réponse est ignoré. */
  private async seule(nom: string, f: () => Promise<unknown>): Promise<void> {
    if (this.enCours.has(nom)) return;
    this.enCours.add(nom);
    try {
      await f();
    } finally {
      this.enCours.delete(nom);
    }
  }

  /** « Connecter », « Déconnecter », « Reconnecter ». Une gare cliquée mais pas
   *  choisie se tranche avant d'ouvrir la liaison. Faux : l'utilisateur a
   *  préféré rester, ou son choix a échoué ; rien n'est ouvert. */
  async basculerConnexion(): Promise<boolean> {
    if (this.etat.connecte) {
      this.deconnexionDemandee = true;
      await this.operation(api.deconnecter());
      return true;
    }
    if (this.choixTableau.aTrancher()) {
      const continuer = await this.choixTableau.trancher({
        // choisir un tableau arrête le suivi : aucun train ne part
        choisir: () => `${t("info.panneau.choisir")}\n${t("info.connecter")}`,
        garder: () => `${t("info.panneau.abandonner")}\n${t(this.trainALaConnexion() ? "info.connecter_suivi" : "info.connecter")}`,
      });
      if (!continuer) return false;
    }
    this.pousserParametres();
    await this.operation(
      api.connecter({
        port: this.portChoisi(),
        bauds: Number(this.baud.value),
        format: this.format.value,
        cible: this.cibleVue(),
        rts_emission: this.rts.checked,
      }),
    );
    return true;
  }

  /** Met à jour le tableau et sa trame ; renvoie false si la composition est invalide. */
  async composer(): Promise<boolean> {
    const positions = this.affichage.montrees();
    try {
      const tr = await api.composer(positions, this.adresse.valeur());
      this.affichage.definirErreur("");
      this.affichage.trame.value = tr.lisible;
      this.affichage.hexa.value = tr.hexa;
      this.affichage.montrerComposition();
      return true;
    } catch (e) {
      this.affichage.definirErreur(texteErreur(e));
      this.affichage.trame.value = "";
      this.affichage.hexa.value = "";
      return false;
    }
  }

  async afficher(): Promise<void> {
    if (!(await this.composer())) {
      this.log(m("affichage.impossible", { erreur: this.affichage.erreur.textContent ?? "" }), "erreur");
      return;
    }
    if (!(await this.ordreAccepte())) return;
    const verifier = this.verifier.checked && !this.envoiSeul();
    await this.operation(api.afficher(this.affichage.positions(), verifier, this.delai.valeur()));
  }

  /** Les palettes BINI du tableau, le reste au bleu ; la composition ne change
   *  pas. Tenu jusqu'à « Mettre sur bleu », un autre envoi ou la déconnexion. */
  async bini(): Promise<void> {
    if (await this.ordreAccepte()) await this.operation(api.bini());
  }

  lireEtat(): Promise<void | undefined> {
    return this.operation(api.lireEtat());
  }

  chercherTableau(): void {
    if (this.etat.recherche === "tableau") {
      void api.arreterRecherche();
      return;
    }
    void this.operation(api.chercherTableau()).then((a) => {
      if (a !== undefined && a !== null) {
        this.adresse.definir(a);
        this.adresseChangee();
      }
    });
  }

  maintenant(): void {
    const d = new Date();
    const p = panneau();
    const [heure, minute] = [p.premier("heure"), p.premier("minute")];
    if (!heure || !minute) return;
    const [ph, pm] = [p.positionNombre(heure.cle, d.getHours()), p.positionNombre(minute.cle, d.getMinutes())];
    if (ph === null || pm === null) return;
    this.affichage.selecteur(heure.cle).definir(ph);
    this.affichage.selecteur(minute.cle).choisir(pm);
  }

  // ------------------------------------------------------------ modules
  /** Action de l'assistant ; un changement d'adresse est d'abord confirmé. */
  async palinc(action: ActionPalinc): Promise<void> {
    let r = await this.operation(api.palinc(action, this.modules.champs()));
    if (!r) return;
    if (r.maj.confirmer) {
      const titre = traduireMessage(r.maj.confirmer.titre);
      const ok = await confirmer({ titre, message: traduireMessage(r.maj.confirmer.message), action: titre, info: "info.confirmer.module" });
      if (!ok) return;
      r = await this.operation(api.palinc(action, this.modules.champs(true)));
      if (!r) return;
    }
    const pageAvant = this.modules.assistant.page;
    this.modules.rendre(r.assistant);
    this.modules.appliquer(r.maj);
    // nouvelle étape : l'ancien statut ne la concerne plus (V10)
    if (r.assistant.page !== pageAvant && !r.assistant.message) this.effacerStatut();
  }

  effacerStatut(): void {
    this.statutTexte = m("etat.pret");
    this.statutNiveau = "info";
    this.rendreStatut();
  }

  /** Étape 00 : ouvre le port avec la liaison choisie, puis étape 01. */
  async demarrer(): Promise<void> {
    if (!this.etat.connecte) {
      if (this.vue !== "modules") this.montrerVue("modules");
      if (!(await this.basculerConnexion())) return;
    }
    await this.palinc("demarrer");
  }

  chercherModules(): void {
    if (this.etat.recherche === "modules") {
      void api.arreterRecherche();
      return;
    }
    this.modules.viderTable();
    void this.operation(api.chercherModules()).then((r) => {
      this.modules.definirProgression(null);
      if (r) this.modules.resultatsRecherche(r);
    });
  }

  // ================================================================== réglages
  reglagesActuels(): Reglages {
    const composition = this.compositionSierre;
    return {
      version: K.version_reglages,
      port: this.portChoisi(),
      liaison: this.liaison(),
      adresse: this.adresse.valeur(),
      delai_verif: this.delai.valeur(),
      maintenir: this.maintenir.checked,
      theme: this.theme.value as Theme,
      journal_ouvert: this.journalOuvert,
      composition,
    };
  }

  /** Toute modification enregistre les réglages 1 s plus tard. */
  planifierSauvegarde(): void {
    if (!this.pret) return;
    window.clearTimeout(this.minuterieSauvegarde);
    this.minuterieSauvegarde = window.setTimeout(() => void this.sauvegarder(), K.delai_sauvegarde_ms);
  }

  async sauvegarder(): Promise<void> {
    window.clearTimeout(this.minuterieSauvegarde);
    this.minuterieSauvegarde = undefined;
    try {
      await api.enregistrerReglages(this.reglagesActuels());
    } catch (e) {
      this.log(messageErreur(e), "alerte");
    }
  }

  /** La croix : réglages et préférences enregistrés, puis fermeture. */
  /** Position et taille pour le prochain démarrage : jamais réduite ;
   *  agrandie : on garde la dernière position normale connue. */
  private async memoriserFenetre(): Promise<void> {
    if (this.d.capture) return;
    const g = await api.geometrieFenetre().catch(() => null);
    if (!g) return;
    const avant = this.prefs.get<Geometrie | null>("disposition.fenetre");
    if (!g.agrandie) this.prefs.set("disposition.fenetre", g);
    else if (avant) this.prefs.set("disposition.fenetre", { ...avant, agrandie: true });
  }

  /** Fenêtre, réglages et préférences : avant de quitter, de relancer ou
   *  d'installer une mise à jour. */
  private async toutEnregistrer(): Promise<void> {
    if (!this.pret) return;
    await this.memoriserFenetre();
    await Promise.all([this.sauvegarder(), this.prefs.maintenant()]);
  }

  async fermer(): Promise<void> {
    await this.toutEnregistrer();
    await api.quitter();
  }

  // ================================================================== apparence
  apparence(): Apparence {
    const p = this.prefs;
    return {
      jeu_clair: p.get("apparence.jeu_clair"),
      jeu_sombre: p.get("apparence.jeu_sombre"),
      accent: p.get("apparence.accent"),
      accent_barre_titre: p.get("apparence.accent_barre_titre"),
      densite: p.get("apparence.densite"),
      taille_texte: p.get("apparence.taille_texte"),
      animations: p.get("apparence.animations"),
      contraste_bordures: p.get("apparence.contraste_bordures"),
      jeux_perso: p.get("apparence.jeux_perso"),
    };
  }

  /** Mode effectif : clé `theme` de reglages.json, « system » suit Windows. */
  mode(): Mode {
    const theme = (this.theme?.value ?? this.d.reglages.theme) as Theme;
    if (theme === "light") return "clair";
    if (theme === "dark") return "sombre";
    return window.matchMedia("(prefers-color-scheme: dark)").matches ? "sombre" : "clair";
  }

  /** Calcule et pose les couleurs (et la barre de titre) d'après les préférences. */
  appliquerApparence(): Calcul {
    let a = this.apparence();
    let mode = this.mode();
    const j = this.jeuApercu;
    if (j) {
      // jeu en cours d'édition : montré dans son mode, comme s'il était choisi
      mode = j.mode;
      a = { ...a, jeux_perso: [...a.jeux_perso.filter((x) => x.id !== j.id), j], [mode === "clair" ? "jeu_clair" : "jeu_sombre"]: j.id };
    }
    const contrasteWindows = window.matchMedia("(forced-colors: active)").matches;
    const calcul = calculer(a, mode, this.accentSysteme, contrasteWindows);
    appliquer(calcul, a, !!this.d.capture);
    this.calculCourant = calcul;
    void api.appliquerFenetre(calcul.couleurs.fond ?? "", calcul.barre).catch(() => undefined);
    this.pageApparence?.rafraichir();
    return calcul;
  }

  /** Mode choisi (Paramètres ou page Apparence) : reglages.json, puis couleurs. */
  async choisirTheme(v: Theme): Promise<void> {
    this.theme.value = v;
    await api.choisirTheme(v);
    this.appliquerApparence();
    this.planifierSauvegarde();
  }

  ouvrirApparence(): void {
    this.ouvrirParametres("apparence");
  }
}

function ecranFatal(texte: string): void {
  document.getElementById("app")?.replaceChildren(
    h("main", { class: "fatal" }, h("h2", { class: "sous-titre erreur" }, t("demarrage.erreur")), h("p", { class: "selectionnable" }, texte)),
  );
}

/** Couleurs par défaut (avant le démarrage ou si le démarrage échoue). */
function apparenceParDefaut(): void {
  const p = new Preferences(defauts(), () => Promise.resolve());
  const a: Apparence = {
    jeu_clair: p.get("apparence.jeu_clair"),
    jeu_sombre: p.get("apparence.jeu_sombre"),
    accent: "jeu",
    accent_barre_titre: false,
    densite: "normale",
    taille_texte: 100,
    animations: true,
    contraste_bordures: false,
    jeux_perso: [],
  };
  const sombre = window.matchMedia("(prefers-color-scheme: dark)").matches;
  appliquer(calculer(a, sombre ? "sombre" : "clair", null), a);
}

async function main(): Promise<void> {
  apparenceParDefaut();
  // avant les préférences : langue de WebView2 (écran d'erreur au démarrage)
  definirLangue(resoudreLangue("systeme", navigator.languages));
  try {
    const d = await api.demarrage();
    if (d.capture) document.documentElement.toggleAttribute("data-sans-animation", true);
    const app = new App(d);
    await app.initialiser();
    // capture d'écran (--capture) : après le redimensionnement par le script
    if (d.capture) window.setTimeout(() => void jouerCapture(app, d.capture ?? ""), 1500);
  } catch (e) {
    ecranFatal(texteErreur(e));
  }
  // la fenêtre n'apparaît qu'une fois l'interface dessinée
  requestAnimationFrame(() => void api.uiPrete());
}

void main();
