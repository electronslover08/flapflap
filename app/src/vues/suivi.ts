// Bandeau de la vue Affichage, à côté des actions : ce que montre le
// tableau (« Au tableau : … »), pourquoi on ne peut pas envoyer, et « Comme en
// gare » (suivi du prochain train de la voie). Pendant le suivi, elle devient
// son bandeau : train, retard, dernière mise à jour, horloge du PC fausse,
// palettes manquantes ou obsolètes employées. La case « BINI automatique au terminus » n'existe que
// pendant le suivi (elle est toujours dans Paramètres > Gare et tableau).
//
// Elle dit aussi pourquoi un bouton est grisé pour de bon (BINI, « Comme en
// gare », heure actuelle) : la description au survol ne se lit qu'à la souris.
//
// Vide, elle ne prend aucune place. Avec un seul tableau, elle est sous les
// actions ; avec le tableau relu, elle est au-dessus, et quand elle grandit ce
// sont les tableaux qui rapetissent : les actions restent sous la souris.
// « Comme en gare » et la case BINI sont dans la rangée des actions.

import { griser, info, type SourceInfo } from "../composants/infobulle";
import { h, icone, unClic, type Icone } from "../dom";
import { rendre, t, traduireMessage } from "../i18n";
import { panneau } from "../panneau";
import type { EtatGare, EtatVeille, Message, TrainGare } from "../types";

export interface ActionsSuivi {
  /** « Comme en gare » ou « Arrêter le suivi ». */
  basculerGare: () => void;
  reglerBini: (actif: boolean) => void;
}

export const GARE_ARRETEE: EtatGare = {
  actif: false, phase: "arret", voie: null, train: null, positions: null, envoye: false,
  manques: [], obsoletes: [], derniere: null, prochaine: null, message: null, horloge: null,
};

/** Ce qui est ouvert : le tableau, le bus des modules, ou rien. */
export type LiaisonOuverte = "tableau" | "modules" | null;

/** « 14:31 », heure suisse comme celle des trains, quel que soit le fuseau du PC. */
const HEURE_SUISSE = new Intl.DateTimeFormat("en-GB", { timeZone: "Europe/Zurich", hour: "2-digit", minute: "2-digit", hourCycle: "h23" });

/** Fin de la durée de l'affichage : l'heure de l'horloge du PC, comme Windows. */
const HEURE_LOCALE = new Intl.DateTimeFormat("en-GB", { hour: "2-digit", minute: "2-digit", hourCycle: "h23" });

/** « Affiché jusqu'à 14:45, puis BINI », « Tableau en veille : BINI », ou rien.
 *  Une heure de fin, pas un compte à rebours : le texte ne change pas seul. */
export function texteVeille(v: EtatVeille | null, maintenant = new Date()): string {
  if (!v) return "";
  if (v.etat === "en_veille") return t("veille.en_veille", { montre: t(`reglage.affichage.veille.${v.montre}`) });
  const demain = new Date(v.fin).toDateString() !== maintenant.toDateString();
  return t(demain ? "veille.compte_demain" : "veille.compte", { heure: HEURE_LOCALE.format(v.fin), ensuite: t(`reglage.affichage.veille.${v.ensuite}`) });
}

/** En dessous, le tableau ne montre pas le retard (`RETARD_MONTRE` de horaire.rs). */
const RETARD_MONTRE = 3;

/** « retard 3 min », « à l'heure », « pas de temps réel », « supprimé »…
 *  Sans temps réel, le retard est inconnu : ce n'est pas « à l'heure ». */
export function etatTrain(x: TrainGare): { texte: string; genre: string }[] {
  const sortie: { texte: string; genre: string }[] = [];
  if (x.supprime) sortie.push({ texte: t("gare.supprime"), genre: "erreur" });
  else if (x.retard === null || x.retard === undefined) sortie.push({ texte: t("gare.pas_temps_reel"), genre: "inconnu" });
  else if (x.retard > 0 && x.retard < RETARD_MONTRE) sortie.push({ texte: t("gare.retard_court", { minutes: x.retard, seuil: RETARD_MONTRE }), genre: "inconnu" });
  else if (x.retard > 0) sortie.push({ texte: t("gare.retard", { minutes: x.retard }), genre: "alerte" });
  else sortie.push({ texte: t("gare.a_l_heure"), genre: "ok" });
  if (x.voie_prevue) sortie.push({ texte: t("gare.voie_changee", { voie: x.voie, prevue: x.voie_prevue }), genre: "alerte" });
  return sortie;
}

export class LigneSuivi {
  readonly element: HTMLDivElement;
  readonly bouton: HTMLButtonElement;
  readonly caseBini = h("input", { type: "checkbox", id: "bini-terminus" });
  readonly etiquetteBini: HTMLLabelElement;
  etat: EtatGare = GARE_ARRETEE;

  private readonly libelleBini = h("span", {});
  /** Annoncé aux lecteurs d'écran, seulement quand le texte change. */
  private readonly principal = h("div", { class: "annonce", role: "status" });
  /** « Mis à jour à 14:31 » : change chaque minute, donc hors de l'annonce. */
  private readonly derniere = h("span", { class: "legende secondaire", hidden: true });
  /** Durée de l'affichage et veille : annoncées à part, une fois par changement. */
  private readonly ligneVeille = h("div", { class: "veille-tableau", role: "status" });
  private veille: EtatVeille | null = null;
  private minuit: number | undefined;
  /** Horloge du PC fausse : annoncée à part, `message` ne la cache pas. */
  private readonly horloge = h("div", { class: "horloge-suivi", role: "alert" });
  private readonly details = h("div", { class: "details-suivi" });
  private dernierPrincipal = "";
  private aide = "";
  private envoi = "";
  private raison: SourceInfo | null = null;
  private raisons: readonly string[] = [];
  private raisonBini: Message | null = null;
  private liaison: LiaisonOuverte = null;

  /** `simulateur` : le dire, le tableau n'est pas vrai mais l'horaire l'est. */
  constructor(a: ActionsSuivi, private readonly simulateur: boolean) {
    this.bouton = h("button", { type: "button", class: "bouton bouton-gare", onclick: unClic(() => a.basculerGare()) });
    info(this.bouton, () => t(this.etat.actif ? "info.gare_arreter" : "gare.info"));
    this.caseBini.addEventListener("change", () => a.reglerBini(this.caseBini.checked));
    this.etiquetteBini = h("label", { class: "case", for: "bini-terminus", hidden: true }, this.caseBini, this.libelleBini);
    info(this.etiquetteBini, () => (this.raisonBini ? rendre(this.raisonBini) : t("reglage.gare.bini_terminus.aide")));
    this.element = h("div", { class: "ligne-suivi", role: "group" }, h("div", { class: "principal" }, this.ligneVeille, this.principal, this.derniere), this.horloge, this.details);
    this.rendre();
  }

  /** Pourquoi les envois sont grisés (V07) ; vide : possibles. */
  definirAide(texte: string, liaison: LiaisonOuverte): void {
    this.aide = texte;
    this.liaison = liaison;
    this.rendre();
  }

  /** « Au tableau : … » quand il diffère de la composition ; vide sinon. */
  definirEnvoi(texte: string): void {
    this.envoi = texte;
    this.rendre();
  }

  /** Durée de l'affichage et veille (`EtatService.veille`). */
  definirVeille(v: EtatVeille | null): void {
    if (JSON.stringify(v) === JSON.stringify(this.veille)) return;
    this.veille = v;
    this.rendre();
  }

  /** « Comme en gare » impossible : pourquoi (null : possible). */
  definirRaison(raison: SourceInfo | null): void {
    this.raison = raison;
    griser(this.bouton, this.etat.actif ? null : raison);
  }

  /** Boutons grisés pour de bon avec ce tableau : pourquoi, en toutes lettres. */
  definirRaisons(raisons: readonly string[]): void {
    this.raisons = raisons;
    this.rendre();
  }

  /** Case « BINI automatique au terminus ». */
  definirBini(coche: boolean, impossible: Message | null): void {
    this.caseBini.checked = coche && impossible === null;
    this.caseBini.disabled = impossible !== null;
    this.raisonBini = impossible;
    info(this.etiquetteBini, () => (this.raisonBini ? rendre(this.raisonBini) : t("reglage.gare.bini_terminus.aide")));
  }

  /** L'utilisateur compose de nouveau : la raison de l'arrêt a été lue. */
  oublierArret(): void {
    if (this.etat.actif || !this.etat.message) return;
    this.etat = { ...this.etat, message: null };
    this.rendre();
  }

  /** Événement `gare` : seule source de l'état du suivi. */
  definirGare(e: EtatGare): void {
    this.etat = e;
    this.rendre();
  }

  traduire(): void {
    this.rendre();
  }

  private rendre(): void {
    this.ecrire();
    this.element.toggleAttribute("data-vide", !this.element.textContent);
  }

  private ecrire(): void {
    const actif = this.etat.actif;
    this.element.toggleAttribute("data-actif", actif);
    this.bouton.replaceChildren(actif ? h("span", { class: "carre-arret", "aria-hidden": "true" }) : icone("vehicle_subway"), h("span", {}, t(actif ? "gare.arreter" : "gare.bouton")));
    griser(this.bouton, actif ? null : this.raison);
    this.element.setAttribute("aria-label", actif ? t("gare.actif", { panneau: panneau().nom() }) : t("gare.region"));
    this.libelleBini.textContent = t("reglage.gare.bini_terminus");
    this.etiquetteBini.hidden = !actif;
    const derniere = actif ? this.etat.derniere : null;
    this.derniere.hidden = !derniere;
    this.derniere.textContent = derniere ? t("gare.derniere", { heure: HEURE_SUISSE.format(derniere) }) : "";
    this.rendreHorloge(actif ? this.etat.horloge : null);
    // pendant le suivi, le compte continue jusqu'à son premier envoi
    this.rendreVeille(this.veille);
    if (actif) this.rendreSuivi();
    else {
      const arret = this.etat.message ? [this.note("info", traduireMessage(this.etat.message))] : [];
      // en veille, « Au tableau : … » dirait la même chose
      const texte = this.aide || (this.veille?.etat === "en_veille" ? "" : this.envoi);
      this.poser(texte ? [h("span", {}, texte)] : arret, [...(texte ? arret : []), ...this.notesDuTableau()]);
    }
  }

  /** Pourquoi la veille ne montre pas BINI, puis les raisons du tableau ; pas
   *  deux fois la même, ni celle que dit déjà le suivi. */
  private notesDuTableau(dit = ""): HTMLElement[] {
    const pasBini = this.veille?.raison ? traduireMessage(this.veille.raison) : "";
    return [
      ...(pasBini ? [this.note("info", t("veille.sans_bini", { raison: pasBini }))] : []),
      ...this.raisons.filter((x) => x !== pasBini && x !== dit).map((x) => this.note("info", x)),
    ];
  }

  /** Réécrite seulement si elle change : l'annonce n'est pas redite. */
  private rendreVeille(v: EtatVeille | null): void {
    window.clearTimeout(this.minuit);
    const maintenant = new Date();
    const texte = texteVeille(v, maintenant);
    this.element.toggleAttribute("data-veille", texte !== "");
    if (texte !== this.ligneVeille.textContent) this.ligneVeille.replaceChildren(...(texte ? [icone("clock", undefined, true), h("span", {}, texte)] : []));
    // « demain » devient l'heure seule à minuit
    const minuit = new Date(maintenant.getFullYear(), maintenant.getMonth(), maintenant.getDate() + 1).getTime();
    if (v?.etat === "compte" && v.fin >= minuit) this.minuit = window.setTimeout(() => this.rendre(), minuit - maintenant.getTime() + 500);
  }

  /** Réécrite seulement si elle change : l'alerte n'est pas redite. */
  private rendreHorloge(m: Message | null): void {
    const texte = m ? traduireMessage(m) : "";
    this.element.toggleAttribute("data-horloge", texte !== "");
    if (texte !== this.horloge.textContent) this.horloge.replaceChildren(...(texte ? [this.note("warning", texte, "alerte")] : []));
  }

  /** Le vrai tableau ne montre pas (encore) ce train : pourquoi. Un refus est déjà
   *  dit par le message du suivi ; avant le premier train, rien à dire. */
  private pasEnvoye(e: EtatGare): string {
    if (e.envoye || !e.positions) return "";
    if (this.liaison === null) return t("gare.apercu");
    if (this.liaison === "modules") return t("affichage.aide_modules");
    return e.message && e.phase !== "aucun_train" && e.phase !== "hors_ligne" ? "" : t("gare.en_attente");
  }

  private rendreSuivi(): void {
    const e = this.etat;
    const message = e.message ? traduireMessage(e.message) : "";
    let principal: Node[];
    let dit = false;
    if (e.phase === "chargement") principal = [h("span", { class: "fort" }, t("gare.chargement"))];
    else if (e.train) {
      const x = e.train;
      const titre = x.terminus ? t("gare.terminus", { ligne: x.nom, heure: x.heure }) : t("gare.train", { ligne: x.nom, heure: x.heure, destination: x.destination });
      principal = [h("span", { class: "fort" }, titre), ...etatTrain(x).map((c) => h("span", { class: "etat-train", "data-genre": c.genre }, c.texte))];
    } else {
      dit = message !== "";
      principal = [h("span", { class: "fort" }, message || (e.phase === "aucun_train" ? t("gare.aucun_train", { voie: e.voie ?? "" }) : t("gare.chargement")))];
    }
    // la gare et la voie sont dans l'en-tête du tableau, avec l'étiquette
    const faits = [t("gare.reconstitue")];
    if (this.simulateur) faits.push(t("gare.simulateur"));
    const attente = this.pasEnvoye(e);
    const p = panneau();
    // tableau changé entre-temps : les palettes de l'ancien train n'y sont pas
    const obsoletes = (e.obsoletes ?? []).filter((v) => p.a(v.module)).map((v) => t("apercu.module", { module: p.libelle(v.module), texte: p.texte(v.module, v.position) }));
    this.poser(principal, [
      ...faits.map((x) => h("p", { class: "legende secondaire" }, x)),
      ...(attente ? [this.note("info", attente)] : []),
      ...(message && !dit ? [this.note(e.phase === "hors_ligne" ? "warning" : "info", message, e.phase === "hors_ligne" ? "alerte" : "")] : []),
      ...(e.manques ?? []).map((m) => this.note("warning", traduireMessage(m), "alerte")),
      ...(obsoletes.length ? [this.note("info", t("gare.obsoletes", { liste: obsoletes.join(" ; ") }))] : []),
      ...this.notesDuTableau(message),
    ]);
  }

  private note(ic: Icone, texte: string, niveau = ""): HTMLElement {
    return h("p", { class: "note-suivi", "data-niveau": niveau || undefined }, icone(ic, undefined, true), h("span", {}, texte));
  }

  private poser(principal: Node[], details: Node[]): void {
    const texte = principal.map((n) => n.textContent ?? "").join(" ");
    // même texte : la zone annoncée n'est pas réécrite (relue sinon)
    if (texte !== this.dernierPrincipal || !texte) this.principal.replaceChildren(...principal);
    this.dernierPrincipal = texte;
    this.details.replaceChildren(...details);
  }
}
