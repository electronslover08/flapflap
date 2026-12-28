// Assistant de démarrage (lot 5) : <dialog> modal intégré (C12), étapes en
// liste de données.
//
// Ouvert seul au premier lancement sur le vrai matériel quand aucun port
// n'est enregistré ; relançable depuis Paramètres > Général. Passer, Échap
// ou Commencer n'enregistrent que la préférence general.assistant_fait ; les
// choix faits dans l'assistant (langue, mode, port, liaison) passent par les
// mêmes contrôles que la page Paramètres.
//
// Test de la liaison : la commande de « Connecter » (port ouvert ; en
// relecture, la connexion pose M2 S0 S1 S3 S4 R4, une question par message) ;
// jamais d'affichage envoyé (service.rs). Le résultat se lit dans les
// messages du journal reçus pendant la connexion (le service répond « Rien »
// même sans réponse du tableau).

import type { ChoixTableau } from "../composants/choix_panneau";
import { surEchap } from "../composants/dialogue";
import { griser, info, retraduireInfos } from "../composants/infobulle";
import { Segmente } from "../composants/segmente";
import { deroulante, h, icone, option, paragraphes, type Icone } from "../dom";
import { rendre, t, type Cle, type Texte } from "../i18n";
import { panneau } from "../panneau";
import type { Liaison, Theme } from "../types";

export interface ResultatTest {
  niveau: "ok" | "alerte" | "erreur";
  texte: Texte;
}

export interface ActionsAssistant {
  /** Options de la liste des langues (valeur, libellé, attribut lang ou ""). */
  langues(): { valeur: string; libelle: string; lang: string }[];
  langue(): string;
  choisirLangue(v: string): void;
  theme(): Theme;
  choisirTheme(v: Theme): void;
  /** Ports proposés (nom, libellé : « COM3 (absent) »…). */
  ports(): { nom: string; libelle: string }[];
  port(): string;
  choisirPort(v: string): void;
  actualiserPorts(): Promise<void>;
  /** Choix de la gare et du tableau (le même que dans Paramètres). */
  choixTableau(): ChoixTableau;
  liaison(): Liaison;
  choisirLiaison(v: Liaison): void;
  /** Port ouvert : liste des ports et actualisation verrouillées (comme dans
   *  Paramètres > Connexion). */
  connecte(): boolean;
  /** Recherche des mises à jour au démarrage (case de la première étape,
   *  toujours montrée avant toute requête). */
  majAuDemarrage(): boolean;
  choisirMaj(v: boolean): void;
  /** null : test possible ; sinon pourquoi (déjà connecté, opération en cours). */
  testImpossible(): string | null;
  tester(): Promise<ResultatTest>;
  /** « Comme en gare » en cours : le test l'arrête, l'étape le dit. */
  suiviActif(): boolean;
  /** Relance avec le simulateur proposée (vrai matériel, hors capture). */
  simulateurPropose(): boolean;
  essayerSimulateur(): void;
  /** Assistant terminé ou passé : préférence general.assistant_fait. */
  fait(): void;
}

interface Etape {
  id: string;
  titre: Cle;
  contenu: () => HTMLElement;
}

const THEMES: readonly Theme[] = ["system", "light", "dark"];

export class Assistant {
  readonly element: HTMLDialogElement;
  private readonly titre = h("h2", { class: "sous-titre", id: "titre-assistant", tabindex: "-1" });
  private readonly numero = h("p", { class: "legende secondaire", id: "etape-assistant" });
  private readonly corps = h("div", { class: "colonne assistant-corps" });
  private readonly btPasser = h("button", { type: "button", class: "bouton discret" });
  private readonly btPrecedent = h("button", { type: "button", class: "bouton" });
  private readonly btSuivant = h("button", { type: "button", class: "bouton accent" });
  private readonly etapes: Etape[];
  private index = 0;
  /** Fermeture vers le simulateur : l'assistant n'est pas « fait ». */
  private versSimulateur = false;
  private resultat: ResultatTest | null = null;
  private enTest = false;
  /** Étape Connexion affichée : bouton de test et message à jour. */
  private majTest: (() => void) | null = null;
  /** Étape « Ta gare et ton tableau » : créée une fois, la recherche reste. */
  private tableau: ChoixTableau | null = null;
  private oublierEchap: (() => void) | null = null;

  constructor(private readonly a: ActionsAssistant) {
    this.etapes = [
      { id: "accueil", titre: "assistant.accueil.titre", contenu: () => this.accueil() },
      { id: "panneau", titre: "assistant.panneau.titre", contenu: () => this.choixTableau() },
      { id: "securite", titre: "assistant.securite.titre", contenu: () => h("div", { class: "colonne texte-long" }, ...paragraphes(t("assistant.securite.texte"))) },
      { id: "connexion", titre: "assistant.connexion.titre", contenu: () => this.connexion() },
      { id: "fin", titre: "assistant.fin.titre", contenu: () => this.fin() },
    ];
    this.element = h(
      "dialog",
      { class: "dialogue assistant", "aria-labelledby": "titre-assistant", "aria-describedby": "etape-assistant" },
      h("div", { class: "contenu" }, h("div", { class: "colonne serree" }, this.numero, this.titre), this.corps),
      h("div", { class: "pied" }, this.btPasser, h("span", { class: "espace" }), this.btPrecedent, this.btSuivant),
    );
    info(this.btPasser, "info.assistant.passer");
    info(this.btPrecedent, "info.assistant.precedent");
    info(this.btSuivant, () => t(this.index === this.etapes.length - 1 ? "info.assistant.terminer" : "info.assistant.suivant"));
    this.btPasser.addEventListener("click", () => this.quitterEtape(() => this.element.close()));
    this.btPrecedent.addEventListener("click", () => this.quitterEtape(() => this.aller(this.index - 1)));
    this.btSuivant.addEventListener("click", () =>
      this.quitterEtape(() => {
        if (this.index < this.etapes.length - 1) this.aller(this.index + 1);
        else this.element.close();
      }),
    );
    // Échap, Passer, Commencer : la fermeture vaut « fait » (relançable) ;
    // jamais vers le simulateur
    this.element.addEventListener("close", () => {
      this.oublierEchap?.();
      this.oublierEchap = null;
      if (!this.versSimulateur) this.a.fait();
      this.element.remove();
    });
  }

  ouverte(): boolean {
    return this.element.open;
  }

  /** Ouvre sur une étape (par défaut : la première). */
  ouvrir(id?: string): void {
    this.versSimulateur = false;
    this.resultat = null;
    if (!this.element.isConnected) document.body.append(this.element);
    if (!this.element.open) this.element.showModal();
    // Échap : fermé par le navigateur, sauf si une gare attend sa réponse
    this.oublierEchap ??= surEchap(this.element, (e) => {
      if (this.etape() !== "panneau" || !this.tableau?.enAttente()) return;
      e.preventDefault();
      this.quitterEtape(() => this.element.close());
    });
    this.aller(Math.max(0, this.etapes.findIndex((e) => e.id === id)));
  }

  /** Changement de langue à chaud : étape courante reconstruite. */
  traduire(): void {
    this.btPasser.textContent = t("assistant.passer");
    this.btPrecedent.textContent = t("assistant.precedent");
    if (this.element.open) this.rendre(false);
  }

  /** État du fil série changé (connexion, opération finie) : test possible ? */
  etatChange(): void {
    if (this.element.open && this.etape() === "connexion") this.majTest?.();
    this.tableau?.etatChange();
  }

  /** Étape courante (captures, tests). */
  etape(): string {
    return this.etapes[this.index]?.id ?? "";
  }

  /** Quitte l'étape ; celle de la gare demande d'abord ce que devient une gare
   *  cliquée mais pas choisie. */
  private quitterEtape(suite: () => void): void {
    if (this.etape() === "panneau" && this.tableau) this.tableau.quitter(suite);
    else suite();
  }

  private aller(i: number): void {
    this.index = Math.min(Math.max(i, 0), this.etapes.length - 1);
    this.rendre(true);
  }

  private rendre(focus: boolean): void {
    const e = this.etapes[this.index];
    if (!e) return;
    const dernier = this.index === this.etapes.length - 1;
    this.numero.textContent = t("assistant.etape", { n: this.index + 1, total: this.etapes.length });
    this.titre.textContent = t(e.titre);
    this.corps.replaceChildren(e.contenu());
    this.btPasser.textContent = t("assistant.passer");
    this.btPasser.hidden = dernier;
    this.btPrecedent.textContent = t("assistant.precedent");
    this.btPrecedent.hidden = this.index === 0;
    this.btSuivant.textContent = t(dernier ? "assistant.terminer" : "assistant.suivant");
    retraduireInfos(this.element);
    // titre de l'étape annoncé par les lecteurs d'écran (focus programmatique)
    if (focus) this.titre.focus();
  }

  // ---------------------------------------------------------------- étapes
  private accueil(): HTMLElement {
    const langue = h("select", { class: "champ", id: "assistant-langue" });
    for (const l of this.a.langues()) {
      const o = option(l.valeur, l.libelle);
      if (l.lang) o.lang = l.lang;
      langue.append(o);
    }
    langue.value = this.a.langue();
    langue.addEventListener("change", () => this.a.choisirLangue(langue.value));
    const mode = new Segmente<Theme>(
      THEMES.map((v) => ({ valeur: v, texte: t(`theme.${v}`), info: `info.theme.${v}` as const })),
      this.a.theme(),
      t("apparence.mode"),
      (v) => this.a.choisirTheme(v),
    );
    const maj = h("input", { type: "checkbox", id: "assistant-maj" });
    maj.checked = this.a.majAuDemarrage();
    maj.addEventListener("change", () => this.a.choisirMaj(maj.checked));
    return h(
      "div",
      { class: "colonne" },
      h("p", {}, t("assistant.accueil.texte")),
      h(
        "div",
        { class: "grille" },
        h("label", { for: "assistant-langue" }, t("reglage.general.langue")),
        deroulante(langue, "espace"),
        h("span", {}, t("apparence.mode")),
        h("div", {}, mode.element),
      ),
      h(
        "label",
        { class: "case haut", for: "assistant-maj" },
        maj,
        h("span", { class: "colonne serree" }, h("span", {}, t("reglage.mises_a_jour.au_demarrage")), h("span", { class: "legende secondaire" }, t("reglage.mises_a_jour.au_demarrage.aide"))),
      ),
      ...this.offreSimulateur(),
    );
  }

  private choixTableau(): HTMLElement {
    const c = (this.tableau ??= this.a.choixTableau());
    c.traduire();
    void c.ouvrir();
    return h("div", { class: "colonne" }, h("p", {}, t("assistant.panneau.texte")), c.element);
  }

  private connexion(): HTMLElement {
    const port = h("select", { class: "champ", id: "assistant-port" });
    const remplir = () => {
      port.replaceChildren(...this.a.ports().map((p) => option(p.nom, p.libelle)));
      if (!port.options.length) port.append(option("", t("ports.aucun_port")));
      port.value = this.a.port();
    };
    remplir();
    port.addEventListener("change", () => this.a.choisirPort(port.value));
    const actualiser = h("button", { type: "button", class: "bouton carre", "aria-label": t("ports.actualiser") }, icone("arrow_sync"));
    info(actualiser, "info.ports");
    actualiser.addEventListener("click", () => void this.a.actualiserPorts().then(remplir));
    const choix = (v: Liaison, libelle: Cle, aide: Cle) => {
      const r = h("input", { type: "radio", name: "assistant-liaison", id: `assistant-${v}`, value: v });
      r.checked = this.a.liaison() === v;
      r.addEventListener("change", () => {
        if (r.checked) this.a.choisirLiaison(v);
      });
      return h(
        "label",
        { class: "case haut", for: `assistant-${v}` },
        r,
        h("span", { class: "colonne serree" }, h("span", {}, t(libelle)), h("span", { class: "legende secondaire" }, t(aide))),
      );
    };
    // résultat : message (InfoBar) aux contrastes contrôlés (texte sur *-fond)
    const statut = h("div", { class: "statut-test", role: "status" });
    const tester = h("button", { type: "button", class: "bouton", id: "assistant-tester" }, icone("plug_connected"), h("span", {}, t("assistant.tester")));
    info(tester, "info.assistant.tester");
    const majTest = () => {
      const raison = this.enTest ? null : this.a.testImpossible();
      griser(tester, this.enTest ? "assistant.test.en_cours" : raison !== null ? () => raison : null);
      port.disabled = this.enTest || this.a.connecte();
      griser(actualiser, this.enTest ? "assistant.test.en_cours" : this.a.connecte() ? "info.ports_connecte" : null);
      if (!port.disabled && port.value !== this.a.port()) remplir();
      const r = this.resultat;
      const [niveau, ic, texte]: [string, Icone, string] = this.enTest
        ? ["info", "arrow_sync", t("assistant.test.en_cours")]
        : r
          ? [r.niveau === "ok" ? "succes" : r.niveau, r.niveau === "ok" ? "checkmark_circle" : r.niveau === "alerte" ? "warning" : "error_circle", rendre(r.texte)]
          : ["info", "info", raison ?? ""];
      statut.replaceChildren(...(texte ? [h("div", { class: "message", "data-niveau": niveau }, icone(ic, undefined, true), h("span", { class: "texte selectionnable" }, texte))] : []));
      // résultat visible même si l'étape défile (grand texte, petite fenêtre)
      if (r) statut.scrollIntoView({ block: "nearest" });
    };
    tester.addEventListener("click", () => {
      this.enTest = true;
      this.resultat = null;
      majTest();
      void this.a.tester().then((r) => {
        this.enTest = false;
        this.resultat = r;
        if (this.etape() === "connexion" && tester.isConnected) majTest();
      });
    });
    majTest();
    this.majTest = majTest;
    return h(
      "div",
      { class: "colonne" },
      h("p", {}, t("assistant.connexion.texte")),
      h(
        "div",
        { class: "grille" },
        h("label", { for: "assistant-port" }, t("parametres.port")),
        h("div", { class: "ligne serree" }, deroulante(port, "espace"), actualiser),
        h("span", { class: "haut" }, t("parametres.liaison")),
        h(
          "div",
          { class: "colonne", role: "radiogroup", "aria-label": t("parametres.liaison") },
          choix("envoi_seul", "liaison.envoi_seul", "assistant.liaison.envoi_seul.aide"),
          choix("relecture", "liaison.relecture", "assistant.liaison.relecture.aide"),
        ),
      ),
      h("div", { class: "colonne serree" }, h("div", { class: "ligne" }, tester), h("p", { class: "legende secondaire" }, t("assistant.test.aide"), this.a.suiviActif() ? ` ${t("assistant.test.suivi")}` : null), statut),
    );
  }

  /** « Pas de tableau ? » : relance avec le simulateur (étape Bienvenue, qui a
   *  la place ; l'étape Connexion dépassait la fenêtre minimale à 125 %). */
  private offreSimulateur(): HTMLElement[] {
    if (!this.a.simulateurPropose()) return [];
    const bouton = h("button", { type: "button", class: "bouton" }, t("assistant.simulateur.bouton"));
    info(bouton, "info.vers_simulateur");
    bouton.addEventListener("click", () => {
      this.versSimulateur = true;
      this.element.close();
      this.a.essayerSimulateur();
    });
    return [h("div", { class: "colonne separe" }, h("p", { class: "legende secondaire" }, t("assistant.simulateur")), bouton)];
  }

  private fin(): HTMLElement {
    const liaison = t(this.a.liaison() === "envoi_seul" ? "liaison.envoi_seul" : "liaison.relecture");
    return h(
      "div",
      { class: "colonne texte-long" },
      h("p", { class: "selectionnable" }, panneau().vue.bloque ? t("panneau.choisir_gare") : t("panneau.actuel", { panneau: panneau().nom() })),
      h("p", { class: "selectionnable" }, t("assistant.fin.resume", { port: this.a.port() || t("ports.aucun_port"), liaison })),
      ...paragraphes(t("assistant.fin.texte")),
    );
  }
}
