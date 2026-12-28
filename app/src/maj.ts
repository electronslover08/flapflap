// Mises à jour (0.7.0) : bandeau sous l'en-tête et carte de la section
// Paramètres > Mises à jour, tirés du même état.
//
// - Rien n'est cherché automatiquement avant que la question ait été posée :
//   case de l'assistant de démarrage, ou bandeau pour qui a déjà un port
//   enregistré (préférence d'état mises_a_jour.choix_fait).
// - Rien n'est installé sans clic, ni pendant une opération, ni tant que les
//   modules sont connectés (calibration en plusieurs étapes) ; le Rust refuse
//   aussi (Service::reserver_arret).
// - Une recherche automatique qui échoue (PC sans Internet) ne va qu'au
//   journal ; demandée par le bouton, son erreur s'affiche dans la carte.

import { h, icone, paragraphes, type Icone } from "./dom";
import { griser, info, type SourceInfo } from "./composants/infobulle";
import { langue, m, rendre, t, type Texte } from "./i18n";
import type { MajDisponible, MajProgression, Niveau } from "./types";

export interface ActionsMaj {
  /** Version installée. */
  version: string;
  /** Matériel simulé ou capture : jamais d'accès à Internet. */
  horsLigne: boolean;
  chercher(): Promise<MajDisponible | null>;
  telecharger(): Promise<void>;
  /** Ne rend la main qu'en cas de refus : sinon l'application se termine. */
  installer(): Promise<void>;
  /** Réglages et préférences enregistrés avant la fermeture. */
  enregistrer(): Promise<void>;
  /** Pourquoi l'installation doit attendre (null : possible). */
  empechement(): Texte | null;
  auDemarrage(): boolean;
  choixFait(): boolean;
  /** Réponse à la question du bandeau. */
  choisir(auDemarrage: boolean): void;
  log(texte: Texte, niveau: Niveau, discret: boolean): void;
  messageErreur(e: unknown): Texte;
}

export type PhaseMaj = "repos" | "recherche" | "a_jour" | "disponible" | "telechargement" | "installation";

interface EtatMaj {
  phase: PhaseMaj;
  maj: MajDisponible | null;
  progression: MajProgression;
  erreur: Texte | null;
  /** « Plus tard » : bandeau fermé jusqu'au prochain démarrage. */
  reporte: boolean;
  /** Question sur la recherche automatique affichée dans le bandeau. */
  question: boolean;
}

/** Octets en mégaoctets, une décimale (« 2,6 »). */
export function mega(octets: number, code = langue()): string {
  return new Intl.NumberFormat(code, { minimumFractionDigits: 1, maximumFractionDigits: 1 }).format(octets / 1_000_000);
}

export class MisesAJour {
  readonly bandeau = h("section", { class: "bandeau-maj", hidden: true });
  readonly carte = h("div", { class: "groupe-parametres carte-maj" });
  /** Annonce aux lecteurs d'écran : le bandeau apparaît loin du focus. */
  readonly annonce = h("span", { class: "lecteur", role: "status" });
  private etat: EtatMaj = { phase: "repos", maj: null, progression: { recu: 0, total: null }, erreur: null, reporte: false, question: false };
  /** Recherche automatique déjà faite depuis l'ouverture. */
  private cherche = false;
  /** Boutons « Installer » et raison de l'attente, mis à jour sans reconstruire. */
  private installables: { bouton: HTMLButtonElement; raison: HTMLElement }[] = [];
  private barres: { barre: HTMLProgressElement; texte: HTMLElement }[] = [];

  constructor(private readonly a: ActionsMaj) {
    this.rendre();
  }

  phase(): PhaseMaj {
    return this.etat.phase;
  }

  /** Au démarrage, et à la fin de l'assistant : question d'abord, puis une
   *  seule recherche par ouverture. */
  async auDemarrage(): Promise<void> {
    if (this.a.horsLigne) return;
    if (!this.a.choixFait()) {
      this.montrer({ question: true });
      return;
    }
    if (this.cherche || !this.a.auDemarrage()) return;
    this.cherche = true;
    await this.chercher(true);
  }

  /** Le choix a été fait ailleurs (assistant, Paramètres). */
  choixConnu(): void {
    if (this.etat.question) this.montrer({ question: false });
  }

  async chercher(automatique = false): Promise<void> {
    if (this.a.horsLigne || !["repos", "a_jour", "disponible"].includes(this.etat.phase)) return;
    this.montrer({ phase: "recherche", erreur: null });
    try {
      const maj = await this.a.chercher();
      this.montrer(maj ? { phase: "disponible", maj, reporte: false } : { phase: "a_jour", maj: null });
      if (!maj && !automatique) this.annonce.textContent = t("maj.a_jour");
      if (maj) this.a.log(m("maj.disponible", { version: maj.version, actuelle: this.a.version }), "info", false);
    } catch (e) {
      const erreur = this.a.messageErreur(e);
      this.a.log(erreur, "alerte", automatique);
      this.montrer({ phase: "repos", maj: null, erreur });
    }
  }

  async installer(): Promise<void> {
    if (this.etat.phase !== "disponible" || this.a.empechement()) return;
    this.montrer({ phase: "telechargement", erreur: null, reporte: false, progression: { recu: 0, total: null } });
    try {
      await this.a.telecharger();
      this.montrer({ phase: "installation" });
      await this.a.enregistrer();
      await this.a.installer();
    } catch (e) {
      // refus (opération commencée entre-temps) ou échec : la version reste
      // proposée, avec la raison
      const erreur = this.a.messageErreur(e);
      this.a.log(erreur, "alerte", false);
      this.montrer({ phase: "disponible", erreur });
    }
  }

  progression(p: MajProgression): void {
    this.etat.progression = p;
    this.majBarres();
  }

  /** État du fil série changé : installation possible ou non. */
  etatChange(): void {
    const raison = this.a.empechement();
    for (const x of this.installables) {
      griser(x.bouton, raison ? () => rendre(raison) : null);
      x.raison.textContent = raison ? rendre(raison) : t("maj.installer_aide");
    }
  }

  /** Change l'état et redessine (aussi : captures d'écran et tests). */
  montrer(e: Partial<EtatMaj>): void {
    const avant = this.etat.phase;
    this.etat = { ...this.etat, ...e };
    this.rendre();
    if (this.etat.phase === "disponible" && avant !== "disponible" && this.etat.maj) {
      this.annonce.textContent = t("maj.disponible", { version: this.etat.maj.version, actuelle: this.a.version });
    }
  }

  traduire(): void {
    this.rendre();
  }

  // ---------------------------------------------------------------- dessin
  private rendre(): void {
    this.installables = [];
    this.barres = [];
    this.rendreBandeau();
    this.rendreCarte();
    this.etatChange();
    this.majBarres();
  }

  private bouton(texte: string, aide: SourceInfo, action: () => void, accent = false): HTMLButtonElement {
    return info(h("button", { type: "button", class: accent ? "bouton accent" : "bouton", onclick: action }, texte), aide);
  }

  private btInstaller(raison: HTMLElement): HTMLButtonElement {
    const bouton = this.bouton(t("maj.installer"), "info.maj.installer", () => void this.installer(), true);
    this.installables.push({ bouton, raison });
    return bouton;
  }

  private barre(): HTMLElement {
    const barre = h("progress", { class: "barre-maj", "aria-label": t("maj.telechargement", { version: this.etat.maj?.version ?? "" }) });
    const texte = h("span", { class: "legende secondaire" });
    this.barres.push({ barre, texte });
    return h("div", { class: "ligne" }, barre, texte);
  }

  private majBarres(): void {
    const { recu, total } = this.etat.progression;
    for (const b of this.barres) {
      if (total) {
        b.barre.max = total;
        b.barre.value = Math.min(recu, total);
        b.texte.textContent = t("maj.recu", { recu: mega(recu), total: mega(total) });
      } else {
        b.barre.removeAttribute("value"); // total inconnu : barre indéterminée
        b.texte.textContent = "";
      }
    }
  }

  private notes(): HTMLElement[] {
    const notes = this.etat.maj?.notes.trim();
    if (!notes) return [];
    // écrites en français dans chaque version publiée
    return [h("details", { class: "nouveautes" }, info(h("summary", {}, t("maj.nouveautes")), "info.maj.nouveautes"), h("div", { class: "colonne texte-long selectionnable", lang: "fr" }, ...paragraphes(notes)))];
  }

  private erreur(): HTMLElement[] {
    const e = this.etat.erreur;
    return e ? [h("p", { class: "message", "data-niveau": "alerte" }, icone("warning", undefined, true), h("span", { class: "texte selectionnable" }, rendre(e)))] : [];
  }

  private rendreBandeau(): void {
    const { phase, maj, question, reporte } = this.etat;
    const poser = (ic: Icone, ...contenu: HTMLElement[]) => {
      this.bandeau.replaceChildren(icone(ic, undefined, true), ...contenu);
      this.bandeau.setAttribute("aria-label", t("maj.region"));
      this.bandeau.hidden = false;
    };
    const corps = (...x: HTMLElement[]) => h("div", { class: "colonne serree espace" }, ...x);
    if (phase === "telechargement" && maj) {
      poser("arrow_download", corps(h("p", { class: "fort" }, t("maj.telechargement", { version: maj.version })), this.barre()));
    } else if (phase === "installation" && maj) {
      poser("arrow_sync", corps(h("p", { class: "fort" }, t("maj.installation", { version: maj.version }))));
    } else if (phase === "disponible" && maj && !reporte) {
      const raison = h("p", { class: "legende secondaire" });
      poser(
        "arrow_download",
        corps(h("p", { class: "fort" }, t("maj.disponible", { version: maj.version, actuelle: this.a.version })), raison, ...this.notes(), ...this.erreur()),
        this.btInstaller(raison),
        this.bouton(t("maj.plus_tard"), "info.maj.plus_tard", () => this.montrer({ reporte: true })),
      );
    } else if (question) {
      poser(
        "question_circle",
        corps(h("p", { class: "fort" }, t("maj.question")), h("p", { class: "legende secondaire" }, t("maj.question.aide"))),
        this.bouton(t("maj.accepter"), "info.maj.accepter", () => this.repondre(true), true),
        this.bouton(t("maj.refuser"), "info.maj.refuser", () => this.repondre(false)),
      );
    } else {
      this.bandeau.replaceChildren();
      this.bandeau.hidden = true;
    }
  }

  private repondre(oui: boolean): void {
    this.montrer({ question: false });
    this.a.choisir(oui);
    void this.auDemarrage();
  }

  private rendreCarte(): void {
    const { phase, maj, erreur } = this.etat;
    const contenu: HTMLElement[] = [h("h3", {}, t("maj.titre")), h("p", { class: "selectionnable" }, t("maj.installee", { version: this.a.version }))];
    const chercher = this.bouton(t("maj.chercher"), "info.maj.chercher", () => void this.chercher());
    griser(chercher, this.a.horsLigne ? "maj.erreur.simulateur" : phase === "recherche" ? "info.maj.recherche" : null);
    if (this.a.horsLigne && phase === "repos") contenu.push(h("p", { class: "legende secondaire" }, t("maj.erreur.simulateur")));
    if (phase === "telechargement") contenu.push(h("p", {}, t("maj.telechargement", { version: maj?.version ?? "" })), this.barre());
    else if (phase === "installation") contenu.push(h("p", {}, t("maj.installation", { version: maj?.version ?? "" })));
    else if (phase === "disponible" && maj) {
      const raison = h("p", { class: "legende secondaire" });
      contenu.push(h("p", { class: "fort" }, t("maj.disponible", { version: maj.version, actuelle: this.a.version })), raison, ...this.notes(), ...this.erreur(), h("div", { class: "ligne" }, this.btInstaller(raison), chercher));
    } else {
      if (phase === "a_jour") contenu.push(h("p", { class: "message", "data-niveau": "succes" }, icone("checkmark_circle", undefined, true), h("span", { class: "texte" }, t("maj.a_jour"))));
      else if (!erreur && !this.a.horsLigne) contenu.push(h("p", { class: "secondaire", role: "status" }, t(phase === "recherche" ? "maj.recherche" : "maj.pas_cherche")));
      contenu.push(...this.erreur(), h("div", { class: "ligne" }, chercher));
    }
    this.carte.replaceChildren(...contenu);
  }
}
