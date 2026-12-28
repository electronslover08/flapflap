// Page « Apparence » (lot 2) : mode (Système / Clair / Sombre, clé `theme` de
// reglages.json), jeu de couleurs de chaque mode, accent (du jeu, de Windows,
// d'une courte liste ou libre), barre de titre, taille du texte, densité,
// animations, bordures renforcées ; contrastes contrôlés (rapport mesuré et
// correction proposée, jamais acceptés en silence) ; jeux personnalisés
// (création depuis un jeu existant, chaque jeton modifiable, export / import
// JSON validé). Tout s'applique en direct ; « Annuler les modifications »
// revient à l'état d'ouverture de la page. Elle rejoindra la page Paramètres
// complète au lot 4 (décision C13).

import { deroulante, h, icone, option } from "../dom";
import { contrasteAffiche, estHex } from "../apparence/couleur";
import { CONTRASTES, GROUPE_DE, GROUPES, JEUX_FOURNIS, NOMS_JETONS, TEINTES, echecsContraste, jeuParId, type AccentSysteme, type Calcul, type Jeu, type Mode } from "../apparence/theme";
import { info } from "../composants/infobulle";
import { Segmente } from "../composants/segmente";
import { locale, t, texte, traduireMessage, type Cle } from "../i18n";
import type { Preferences } from "../preferences";
import type { Import, Theme } from "../types";

export interface ContexteApparence {
  prefs: Preferences;
  theme(): Theme;
  choisirTheme(t: Theme): void;
  accentSysteme(): AccentSysteme | null;
  /** Couleurs actuellement appliquées. */
  calcul(): Calcul;
  /** Aperçu en direct d'un jeu en cours d'édition (null : fin d'aperçu). */
  previsualiser(jeu: Jeu | null): void;
  exporter(jeu: Jeu): Promise<void>;
  importer(): Promise<Import>;
}

/** Clés de la section Apparence (taille du texte, animations et bordures :
 *  section Accessibilité ; densité : section Disposition). */
const CLES = ["apparence.jeu_clair", "apparence.jeu_sombre", "apparence.accent", "apparence.accent_barre_titre", "apparence.jeux_perso"];

/** Nom affiché d'un jeu (fourni : traduit ; personnalisé : son nom). */
export function nomJeu(j: Jeu): string {
  return j.nom ?? texte(`jeu.${j.id}`);
}

function interrupteur(id: string, cle: Cle, f: (v: boolean) => void): { label: HTMLLabelElement; input: HTMLInputElement } {
  const input = h("input", { type: "checkbox", role: "switch", class: "interrupteur", id, onchange: () => f(input.checked) });
  return { input, label: h("label", { class: "case", for: id }, input, h("span", {}, t(cle))) };
}

/** Apparence (lot 2), intégrée à la page Paramètres (lot 4) : section
 *  « Apparence », aperçu en direct à côté (ou dessous si la place manque). */
export class PageApparence {
  readonly element: HTMLElement;
  /** Section visible : les contrôles suivent les préférences. */
  private actif = false;
  private readonly desabonner: () => void;
  /** Rafraîchissement déjà prévu (changements groupés). */
  private prevu = false;
  private readonly mode: Segmente<Theme>;
  private readonly jeuClair = h("select", { class: "champ", id: "app-jeu-clair" });
  private readonly jeuSombre = h("select", { class: "champ", id: "app-jeu-sombre" });
  private readonly radiosAccent: Record<"jeu" | "systeme" | "perso", HTMLInputElement>;
  private readonly pastilleSysteme = h("span", { class: "pastille-couleur" });
  private readonly teintes: HTMLButtonElement[];
  private readonly couleurLibre = h("input", { type: "color", class: "choix-couleur", id: "app-accent-libre" });
  private readonly hexLibre = h("input", { class: "champ court mono", id: "app-accent-hex", spellcheck: false, maxLength: 7 });
  private readonly barreTitre: HTMLInputElement;
  private readonly contrastes = h("div", { class: "colonne", role: "status" });
  private readonly listePerso = h("div", { class: "liste-jeux" });
  private readonly base = h("select", { class: "champ", id: "app-base" });
  private readonly retour = h("p", { class: "secondaire", role: "status" });
  private readonly editeur: EditeurJeu;

  constructor(private readonly c: ContexteApparence) {
    const p = c.prefs;
    this.mode = new Segmente<Theme>(
      [
        { valeur: "system", texte: t("theme.system"), info: "info.theme.system" },
        { valeur: "light", texte: t("theme.light"), info: "info.theme.light" },
        { valeur: "dark", texte: t("theme.dark"), info: "info.theme.dark" },
      ],
      c.theme(),
      t("apparence.mode"),
      (v) => c.choisirTheme(v),
    );
    this.jeuClair.addEventListener("change", () => p.set("apparence.jeu_clair", this.jeuClair.value));
    this.jeuSombre.addEventListener("change", () => p.set("apparence.jeu_sombre", this.jeuSombre.value));
    const radio = (v: string) => h("input", { type: "radio", name: "app-accent", id: `app-accent-${v}`, value: v, onchange: () => this.choisirAccent(v) });
    this.radiosAccent = { jeu: radio("jeu"), systeme: radio("systeme"), perso: radio("perso") };
    this.teintes = TEINTES.map((hex) => {
      const b = h("button", { type: "button", class: "teinte", "data-couleur": hex, "aria-label": t("apparence.teinte", { couleur: hex }), onclick: () => p.set("apparence.accent", hex) });
      b.style.backgroundColor = hex;
      return info(b, "info.teinte");
    });
    this.couleurLibre.addEventListener("input", () => p.set("apparence.accent", this.couleurLibre.value));
    this.hexLibre.addEventListener("change", () => {
      const v = this.hexLibre.value.trim().toLowerCase();
      const ok = estHex(v) && p.set("apparence.accent", v);
      this.hexLibre.setAttribute("aria-invalid", String(!ok));
    });
    this.barreTitre = interrupteur("app-barre", "apparence.barre_titre", (v) => p.set("apparence.accent_barre_titre", v)).input;
    this.editeur = new EditeurJeu(c, (j) => this.enregistrerJeu(j));

    const section = (titre: Cle, ...enfants: Node[]) => h("section", { class: "section-reglages" }, h("h3", {}, t(titre)), ...enfants);
    const ligne = (pour: string, cle: Cle, ...ctrl: Node[]) => [h("label", { for: pour }, t(cle)), h("div", { class: "ligne" }, ...ctrl)];
    const reglages = h(
      "div",
      { class: "reglages-apparence" },
      section(
        "apparence.section.mode",
        h("div", { class: "grille" }, h("span", {}, t("apparence.mode")), this.mode.element, ...ligne("app-jeu-clair", "apparence.jeu_clair", deroulante(this.jeuClair)), ...ligne("app-jeu-sombre", "apparence.jeu_sombre", deroulante(this.jeuSombre))),
      ),
      section(
        "apparence.section.accent",
        h(
          "div",
          { class: "colonne", role: "radiogroup", "aria-label": t("apparence.section.accent") },
          h("label", { class: "case", for: "app-accent-jeu" }, this.radiosAccent.jeu, h("span", {}, t("apparence.accent.jeu"))),
          h("label", { class: "case", for: "app-accent-systeme" }, this.radiosAccent.systeme, h("span", {}, t("apparence.accent.systeme")), this.pastilleSysteme),
          h("label", { class: "case", for: "app-accent-perso" }, this.radiosAccent.perso, h("span", {}, t("apparence.accent.perso"))),
          h("div", { class: "ligne teintes" }, ...this.teintes, this.couleurLibre, h("label", { class: "lecteur", for: "app-accent-hex" }, t("apparence.accent.hex")), this.hexLibre),
        ),
        h("label", { class: "case", for: "app-barre" }, this.barreTitre, h("span", {}, t("apparence.barre_titre"))),
      ),
      section("apparence.section.contrastes", this.contrastes),
      section(
        "apparence.section.perso",
        this.listePerso,
        h(
          "div",
          { class: "ligne" },
          h("label", { for: "app-base" }, t("apparence.perso.base")),
          deroulante(this.base),
          info(h("button", { type: "button", class: "bouton", onclick: () => this.creerJeu() }, icone("add"), t("apparence.perso.creer")), "info.jeu.creer"),
          info(h("button", { type: "button", class: "bouton", onclick: () => void this.importerJeu() }, icone("arrow_upload"), t("apparence.perso.importer")), "info.jeu.importer"),
        ),
        this.retour,
      ),
    );

    this.element = h(
      "div",
      { class: "apparence-integree" },
      h("div", { class: "corps-apparence" }, reglages, apercuApparence()),
      this.editeur.element,
    );
    this.desabonner = p.abonner((cle) => {
      if (!cle.startsWith("apparence.") || this.prevu) return;
      this.prevu = true;
      queueMicrotask(() => {
        this.prevu = false;
        this.rafraichir();
      });
    });
  }

  /** Section montrée : les contrôles suivent les préférences. (« Annuler les
   *  modifications » : action de la page Paramètres, pour toutes les sections.) */
  ouvrir(): void {
    this.actif = true;
    this.rafraichir();
  }

  fermer(): void {
    this.actif = false;
    this.editeur.fermer(false);
  }

  /** Page remplacée (changement de langue) : plus d'abonnement. */
  detruire(): void {
    this.fermer();
    this.desabonner();
  }

  /** « Réinitialiser la section » : apparence par défaut (jeux personnalisés
   *  gardés) et mode « Système » (seule clé de reglages.json touchée). */
  reinitialiser(): void {
    this.c.prefs.reinitialiser(CLES.filter((c) => c !== "apparence.jeux_perso"));
    this.c.choisirTheme("system");
    this.retour.textContent = t("apparence.reinitialise");
  }

  private choisirAccent(v: string): void {
    const p = this.c.prefs;
    if (v === "jeu" || v === "systeme") p.set("apparence.accent", v);
    else p.set("apparence.accent", estHex(p.get<string>("apparence.accent")) ? p.get<string>("apparence.accent") : (TEINTES[0] ?? "jeu"));
  }

  /** Tous les contrôles d'après les préférences et le calcul appliqué. */
  rafraichir(): void {
    if (!this.actif) return;
    const p = this.c.prefs;
    const perso = p.get<Jeu[]>("apparence.jeux_perso");
    const tous = [...JEUX_FOURNIS, ...perso];
    const remplir = (s: HTMLSelectElement, valeur: string) => {
      s.replaceChildren(...tous.map((j) => option(j.id, `${nomJeu(j)} (${t(j.mode === "clair" ? "apparence.mode.clair" : "apparence.mode.sombre")})`)));
      s.value = valeur;
    };
    remplir(this.jeuClair, p.get("apparence.jeu_clair"));
    remplir(this.jeuSombre, p.get("apparence.jeu_sombre"));
    remplir(this.base, this.base.value || "windows-clair");
    this.mode.definir(this.c.theme());
    const accent = p.get<string>("apparence.accent");
    const sorte = accent === "jeu" || accent === "systeme" ? accent : "perso";
    this.radiosAccent[sorte].checked = true;
    const sys = this.c.accentSysteme();
    this.radiosAccent.systeme.disabled = !sys;
    this.pastilleSysteme.hidden = !sys;
    if (sys) {
      this.pastilleSysteme.style.backgroundColor = sys.accent;
      this.pastilleSysteme.title = sys.accent;
    }
    for (const b of this.teintes) b.setAttribute("aria-pressed", String(b.dataset.couleur === accent));
    // couleur libre : l'accent choisi, sinon celui appliqué (point de départ)
    const affiche = estHex(accent) ? accent : (this.c.calcul().couleurs.accent ?? "");
    if (estHex(affiche)) this.couleurLibre.value = affiche;
    this.hexLibre.value = estHex(accent) ? accent : "";
    this.hexLibre.placeholder = "#RRGGBB";
    this.barreTitre.checked = p.get("apparence.accent_barre_titre");
    this.majContrastes();
    this.listePerso.replaceChildren(
      ...(perso.length
        ? perso.map((j) =>
            h(
              "div",
              { class: "jeu-perso" },
              h("span", { class: "espace" }, nomJeu(j), " ", h("span", { class: "secondaire" }, `(${t(j.mode === "clair" ? "apparence.mode.clair" : "apparence.mode.sombre")})`)),
              info(h("button", { type: "button", class: "bouton petit", onclick: () => this.editeur.ouvrir(j) }, t("apparence.perso.modifier")), "info.jeu.modifier"),
              info(h("button", { type: "button", class: "bouton petit", onclick: () => void this.c.exporter(j) }, icone("arrow_download", undefined, true), t("apparence.perso.exporter")), "info.jeu.exporter"),
              info(h("button", { type: "button", class: "bouton petit", onclick: () => this.supprimerJeu(j) }, t("apparence.perso.supprimer")), "info.jeu.supprimer"),
            ),
          )
        : [h("p", { class: "secondaire" }, t("apparence.perso.aucun"))]),
    );
  }

  private majContrastes(): void {
    const calcul = this.c.calcul();
    const echecs = echecsContraste(calcul.couleurs);
    if (!echecs.length) {
      this.contrastes.replaceChildren(h("p", { class: "ligne" }, icone("checkmark_circle"), t("apparence.contrastes.ok", { n: CONTRASTES.length, jeu: nomJeu(calcul.jeu) })));
      return;
    }
    this.contrastes.replaceChildren(
      h("p", { class: "alerte" }, t("apparence.contrastes.echecs", { n: echecs.length, jeu: nomJeu(calcul.jeu) })),
      ...echecs.map((e) =>
        h(
          "p",
          { class: "ligne" },
          icone("warning"),
          t("apparence.contrastes.echec", {
            avant: texte(`jeton.${e.avant}`),
            fond: texte(`jeton.${e.fond}`),
            mesure: nombre(e.mesure, 2),
            minimum: nombre(e.minimum),
          }),
          e.correction && calcul.jeu.nom !== undefined
            ? info(h("button", { type: "button", class: "bouton petit", onclick: () => this.corriger(calcul.jeu, e.avant, e.correction ?? "") }, t("apparence.contrastes.corriger", { couleur: e.correction })), "info.jeu.corriger")
            : h("span", { class: "secondaire" }, e.correction ? t("apparence.contrastes.copie") : ""),
        ),
      ),
    );
  }

  private corriger(jeu: Jeu, jeton: string, couleur: string): void {
    this.enregistrerJeu({ ...jeu, couleurs: { ...jeu.couleurs, [jeton]: couleur } });
  }

  /** Nouveau jeu personnalisé à partir d'un jeu existant (éditeur ouvert). */
  creerDepuis(id: string): void {
    this.base.value = id;
    this.creerJeu();
  }

  private creerJeu(): void {
    const perso = this.c.prefs.get<Jeu[]>("apparence.jeux_perso");
    const base = jeuParId(this.base.value, perso, "clair");
    let n = 1;
    while (perso.some((j) => j.id === `perso-${n}`)) n++;
    this.editeur.ouvrir({ ...structuredClone(base), id: `perso-${n}`, nom: t("apparence.perso.nom_defaut", { base: nomJeu(base) }).slice(0, 40), barre: "jeu" });
  }

  private enregistrerJeu(j: Jeu): void {
    const perso = this.c.prefs.get<Jeu[]>("apparence.jeux_perso").filter((x) => x.id !== j.id);
    const ok = this.c.prefs.set("apparence.jeux_perso", [...perso, j]);
    this.retour.textContent = ok ? t("apparence.perso.enregistre", { nom: nomJeu(j) }) : t("apparence.perso.refuse");
  }

  private supprimerJeu(j: Jeu): void {
    const p = this.c.prefs;
    p.set("apparence.jeux_perso", p.get<Jeu[]>("apparence.jeux_perso").filter((x) => x.id !== j.id));
    for (const cle of ["apparence.jeu_clair", "apparence.jeu_sombre"]) if (p.get(cle) === j.id) p.set(cle, p.defaut(cle));
    this.retour.textContent = t("apparence.perso.supprime", { nom: nomJeu(j) });
  }

  private async importerJeu(): Promise<void> {
    const r = await this.c.importer();
    if (r.resultat === "annule") return;
    if (r.resultat === "refus") {
      this.retour.textContent = `${t("apparence.perso.import_refuse")} ${r.erreurs.map(traduireMessage).join(" ")}`;
      return;
    }
    const perso = this.c.prefs.get<Jeu[]>("apparence.jeux_perso");
    let jeu = r.jeu;
    // identifiant déjà pris (ou réservé à un jeu fourni) : renommé
    if (JEUX_FOURNIS.some((x) => x.id === jeu.id) || perso.some((x) => x.id === jeu.id)) {
      let n = 2;
      while (perso.some((x) => x.id === `${jeu.id.slice(0, 36)}-${n}`)) n++;
      jeu = { ...jeu, id: `${jeu.id.slice(0, 36)}-${n}` };
    }
    jeu = { ...jeu, nom: jeu.nom ?? jeu.id };
    this.enregistrerJeu(jeu);
  }
}

/** Nombre dans la langue de l'interface (« 4,54 » en français). */
function nombre(n: number, decimales = 0): string {
  return new Intl.NumberFormat(locale(), { minimumFractionDigits: decimales, maximumFractionDigits: Math.max(decimales, 1) }).format(n);
}

/** Échantillon de l'interface, aux couleurs appliquées (aperçu en direct). */
function apercuApparence(): HTMLElement {
  const message = (niveau: string, ic: Parameters<typeof icone>[0], cle: Cle) => h("div", { class: "message", "data-niveau": niveau }, icone(ic), h("span", { class: "texte" }, t(cle)));
  return h(
    "aside",
    { class: "apercu-apparence", "aria-label": t("apparence.apercu") },
    h("h3", {}, t("apparence.apercu")),
    h("p", {}, t("apparence.apercu.texte"), " ", h("span", { class: "secondaire" }, t("apparence.apercu.secondaire"))),
    h(
      "div",
      { class: "ligne" },
      info(h("button", { type: "button", class: "bouton accent", tabIndex: -1 }, t("apparence.apercu.accent")), "info.exemple"),
      info(h("button", { type: "button", class: "bouton", tabIndex: -1 }, t("apparence.apercu.bouton")), "info.exemple"),
      info(h("button", { type: "button", class: "bouton", disabled: true, tabIndex: -1 }, t("apparence.apercu.desactive")), "info.exemple"),
    ),
    h("input", { class: "champ", value: t("apparence.apercu.champ"), tabIndex: -1, "aria-label": t("apparence.apercu.champ") }),
    h(
      "div",
      { class: "ligne" },
      h("label", { class: "case" }, h("input", { type: "checkbox", checked: true, tabIndex: -1 }), t("apparence.apercu.case")),
      h("label", { class: "case" }, h("input", { type: "radio", checked: true, tabIndex: -1 }), t("apparence.apercu.radio")),
    ),
    message("info", "info", "apparence.apercu.info"),
    message("succes", "checkmark_circle", "apparence.apercu.succes"),
    message("alerte", "warning", "apparence.apercu.alerte"),
    message("erreur", "error_circle", "apparence.apercu.erreur"),
    h(
      "pre",
      { class: "journal-texte" },
      ...(
        [
          ["", "apparence.apercu.journal.info"],
          ["ok", "apparence.apercu.journal.ok"],
          ["envoi", "apparence.apercu.journal.envoi"],
          ["reception", "apparence.apercu.journal.reception"],
          ["alerte", "apparence.apercu.journal.alerte"],
          ["erreur", "apparence.apercu.journal.erreur"],
        ] as const
      ).map(([classe, cle]) => h("span", { class: classe || undefined }, `12:00:00  ${t(cle)}\n`)),
    ),
  );
}

/** Éditeur d'un jeu personnalisé : chaque jeton, contraste mesuré, retour au jeu de base. */
class EditeurJeu {
  readonly element: HTMLDialogElement;
  private jeu: Jeu | null = null;
  private base: Jeu | null = null;
  private readonly nom = h("input", { class: "champ moyen", id: "edit-nom", maxLength: 40 });
  private readonly modeJeu: Segmente<Mode>;
  private readonly barre = h("select", { class: "champ", id: "edit-barre" });
  private readonly corps = h("div", { class: "editeur-jetons" });
  private readonly erreurs = h("p", { class: "erreur", role: "alert" });

  constructor(
    private readonly c: ContexteApparence,
    private readonly enregistrer: (j: Jeu) => void,
  ) {
    this.modeJeu = new Segmente<Mode>(
      [
        // libellés de bouton (majuscule) : « (clair) » reste pour les listes
        { valeur: "clair", texte: t("theme.light"), info: "info.jeu.mode_clair" },
        { valeur: "sombre", texte: t("theme.dark"), info: "info.jeu.mode_sombre" },
      ],
      "clair",
      t("apparence.perso.mode"),
      (v) => this.modifier({ mode: v }),
    );
    this.barre.append(option("jeu", t("apparence.perso.barre_jeu")), option("systeme", t("apparence.perso.barre_systeme")));
    this.barre.addEventListener("change", () => this.modifier({ barre: this.barre.value as "jeu" | "systeme" }));
    this.nom.addEventListener("input", () => this.modifier({ nom: this.nom.value }));
    this.element = h(
      "dialog",
      { class: "dialogue editeur", "aria-labelledby": "titre-editeur", oncancel: () => this.fermer(false) },
      h(
        "div",
        { class: "contenu" },
        h("h2", { class: "sous-titre", id: "titre-editeur" }, t("apparence.perso.editeur")),
        h("div", { class: "grille" }, h("label", { for: "edit-nom" }, t("apparence.perso.nom")), this.nom, h("span", {}, t("apparence.perso.mode")), this.modeJeu.element, h("label", { for: "edit-barre" }, t("apparence.perso.barre")), deroulante(this.barre)),
        this.corps,
        this.erreurs,
      ),
      h(
        "div",
        { class: "pied" },
        info(h("button", { type: "button", class: "bouton", onclick: () => this.retablirTout() }, icone("arrow_reset"), t("apparence.perso.tout_retablir")), "info.jeu.tout_retablir"),
        h("span", { class: "espace" }),
        info(h("button", { type: "button", class: "bouton", onclick: () => this.fermer(false) }, t("commun.annuler")), "info.jeu.annuler"),
        info(h("button", { type: "button", class: "bouton accent", onclick: () => this.fermer(true) }, t("commun.enregistrer")), "info.jeu.enregistrer"),
      ),
    );
  }

  ouvrir(j: Jeu): void {
    this.jeu = structuredClone(j);
    this.base = structuredClone(j);
    this.nom.value = j.nom ?? "";
    this.modeJeu.definir(j.mode);
    this.barre.value = j.barre;
    this.construire();
    this.c.previsualiser(this.jeu);
    if (!this.element.open) this.element.showModal();
  }

  fermer(garder: boolean): void {
    if (garder && this.jeu) {
      const nom = this.jeu.nom?.trim() ?? "";
      if (!nom) {
        this.erreurs.textContent = t("theme.erreur.nom", { max: 40 });
        return;
      }
      this.enregistrer({ ...this.jeu, nom });
    }
    this.c.previsualiser(null);
    this.jeu = null;
    if (this.element.open) this.element.close();
  }

  private modifier(m: Partial<Jeu>): void {
    if (!this.jeu) return;
    Object.assign(this.jeu, m);
    this.c.previsualiser(this.jeu);
    this.majContrastes();
  }

  private retablirTout(): void {
    if (!this.jeu || !this.base) return;
    this.jeu.couleurs = structuredClone(this.base.couleurs);
    this.construire();
    this.c.previsualiser(this.jeu);
  }

  /** Une ligne par jeton, groupée : couleur, valeur, contraste, retour à la base. */
  private construire(): void {
    const j = this.jeu;
    if (!j) return;
    const groupes = GROUPES.map((g) =>
      h(
        "fieldset",
        { class: "groupe-jetons" },
        h("legend", {}, texte(`groupe.${g}`)),
        ...NOMS_JETONS.filter((n) => GROUPE_DE[n] === g).map((n) => this.ligneJeton(n)),
      ),
    );
    this.corps.replaceChildren(...groupes);
    this.majContrastes();
  }

  private ligneJeton(n: string): HTMLElement {
    const j = this.jeu;
    const valeur = j?.couleurs[n] ?? "";
    const couleur = h("input", { type: "color", class: "choix-couleur", value: valeur, "aria-label": texte(`jeton.${n}`) });
    const hex = h("input", { class: "champ court mono", value: valeur, maxLength: 7, spellcheck: false, "aria-label": t("apparence.accent.hex") });
    const badge = h("span", { class: "badge-contraste", "data-jeton": n });
    const definir = (v: string) => {
      if (!this.jeu || !estHex(v)) {
        hex.setAttribute("aria-invalid", "true");
        return;
      }
      hex.removeAttribute("aria-invalid");
      this.jeu.couleurs[n] = v.toLowerCase();
      couleur.value = v.toLowerCase();
      hex.value = v.toLowerCase();
      this.c.previsualiser(this.jeu);
      this.majContrastes();
    };
    couleur.addEventListener("input", () => definir(couleur.value));
    hex.addEventListener("change", () => definir(hex.value.trim()));
    const retablir = h("button", { type: "button", class: "bouton petit carre", "aria-label": t("apparence.perso.retablir"), onclick: () => definir(this.base?.couleurs[n] ?? valeur) }, icone("arrow_reset", undefined, true));
    info(retablir, "info.jeu.retablir");
    return h("div", { class: "ligne serree jeton" }, h("span", { class: "nom-jeton" }, texte(`jeton.${n}`)), couleur, hex, badge, retablir);
  }

  /** Pour chaque jeton de texte : le contraste le plus faible de ses paires. */
  private majContrastes(): void {
    const j = this.jeu;
    if (!j) return;
    const echecs = echecsContraste(j.couleurs);
    for (const badge of this.corps.querySelectorAll<HTMLElement>(".badge-contraste")) {
      const n = badge.dataset.jeton ?? "";
      const paires = CONTRASTES.filter((p) => p.avant === n);
      if (!paires.length) {
        badge.textContent = "";
        continue;
      }
      const pire = paires.map((p) => ({ p, r: contrasteAffiche(j.couleurs[p.avant] ?? "", j.couleurs[p.fond] ?? "") })).sort((a, b) => a.r - b.r)[0];
      if (!pire) continue;
      const ok = pire.r >= pire.p.minimum;
      badge.dataset.etat = ok ? "ok" : "ko";
      badge.textContent = `${nombre(pire.r, 2)}:1`;
      badge.title = t("apparence.contrastes.paire", { fond: texte(`jeton.${pire.p.fond}`), minimum: nombre(pire.p.minimum) });
    }
    this.erreurs.textContent = echecs.length ? t("apparence.contrastes.echecs", { n: echecs.length, jeu: j.nom ?? j.id }) : "";
  }
}
