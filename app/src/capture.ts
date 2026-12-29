// Scénarios des captures d'écran (outils/captures.ps1, option --capture), joués
// par l'interface elle-même sur le matériel simulé (--simulateur) : mêmes
// chemins de code qu'un utilisateur. Sans effet hors du simulateur.
//
// Témoin : toutes les 500 ms, l'interface écrit capture-temoin.json (dossier des
// réglages imposés) : calque ouvert et calque attendu, vue, textes tronqués ou
// débordants. Le script le relit après chaque capture et recommence une capture
// dont l'état ne correspond pas au scénario (clic extérieur pendant la capture).

import { api } from "./api";
import { calqueOuvert } from "./composants/calques";
import type { App } from "./main";
import { panneau } from "./panneau";
import { positionMinute, type Cle } from "./tables";
import type { ResumePanneau, Veille } from "./types";

/** Version d'exemple des captures : celle d'après la version installée. */
function versionSuivante(installee: string): string {
  const [majeure = 0, mineure = 0] = installee.split(".").map((x) => Number.parseInt(x, 10));
  return `${majeure}.${mineure + 1}.0`;
}

const pause = (ms: number) => new Promise<void>((r) => window.setTimeout(r, ms));

async function libre(app: App): Promise<void> {
  for (let i = 0; i < 1200 && app.etat.occupe; i++) await pause(50);
}

/** Départ 14:32, IC, via Sion, secteur A, via Lausanne, Genève Aéroport. */
async function composer(app: App): Promise<void> {
  const choix: [Cle, number][] = [
    ["heure", 14],
    ["minute", positionMinute(32)],
    ["categorie", 4],
    ["via1", 15],
    ["remarque", 14],
    ["via2", 8],
    ["destination", 12],
  ];
  for (const [cle, pos] of choix) app.affichage.selecteur(cle).definir(pos);
  await app.composer();
}

async function connecter(app: App): Promise<void> {
  if (!app.etat.connecte) await app.basculerConnexion();
  await libre(app);
}

/** « Maintenir l'affichage », avec une durée et une veille. */
function regler(app: App, minutes: number, veille: Veille): void {
  app.maintenir.checked = true;
  app.maintenir.dispatchEvent(new Event("change"));
  app.prefs.set("affichage.duree_min", minutes);
  app.prefs.set("affichage.veille", veille);
}

function relecture(app: App, verifier = false): void {
  app.liaisons.relecture.checked = true;
  app.changerLiaison(false);
  app.verifier.checked = verifier;
}

/** Tableau de la liste (public ou importé dans le dossier de la capture). */
async function choisirTableau(app: App, trouver: (p: ResumePanneau) => boolean, voie: string | null = null): Promise<void> {
  const l = await api.listerPanneaux();
  const p = l.panneaux.find((x) => trouver(x) && !x.refus);
  if (!p) throw new Error("tableau de capture introuvable");
  await app.choisirPanneau({ id: p.id, gare: p.gare, voie: voie ?? p.voies?.[0] ?? null, type: p.type, textes: p.textes });
}

/** Une palette imprimée par module, valables et obsolètes, pour Valbourg. */
async function composerValbourg(app: App): Promise<void> {
  const choix: [string, number][] = [["heure", 9], ["minute", 41], ["categorie", 3], ["via1", 5], ["remarque", 3], ["via2", 6], ["destination", 9]];
  for (const [cle, pos] of choix) app.affichage.selecteur(cle).definir(pos);
  await app.composer();
}

/** Bouton d'ordre non prouvé : la question, puis l'accord. */
async function accepterOrdre(action: Promise<unknown>): Promise<void> {
  await pause(300);
  document.querySelector<HTMLButtonElement>("dialog[open] .pied .accent")?.click();
  await action;
}

async function choisirGare(app: App, recherche: string): Promise<void> {
  await pause(400);
  const champ = app.choixTableau.recherche;
  champ.value = recherche;
  champ.dispatchEvent(new Event("input"));
  app.choixTableau.element.querySelector<HTMLElement>(".option-gare")?.click();
  await pause(400);
}

/** Tableaux, BINI, « Comme en gare », palettes obsolètes (0.8.0). Renvoie le
 *  calque attendu, ou undefined si le scénario n'est pas d'ici. */
async function jouerTableaux(app: App, scenario: string): Promise<string | null | undefined> {
  // « tableau-p5v-2 » : premier tableau public de ce type, sans textes
  if (scenario.startsWith("tableau-")) {
    const slug = (type: string) => type.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/-$/, "");
    await choisirTableau(app, (p) => !p.textes && slug(p.type) === scenario.slice("tableau-".length));
    const p = panneau();
    p.modules.forEach((x, i) => app.affichage.selecteur(x.cle).definir(i % 5 === 4 ? x.neutre : 3 + i));
    await app.composer();
    return null;
  }
  switch (scenario) {
    case "bini":
      await connecter(app);
      await composer(app);
      await app.bini();
      await libre(app);
      return null;
    case "comme-en-gare":
    case "gare-a-l-heure":
    case "gare-retard":
    case "gare-supprime":
    case "gare-change-de-voie":
    case "gare-terminus":
    case "gare-aucun-train":
    case "gare-hors-ligne":
    case "gare-horloge":
    case "gare-hors-ligne-horloge":
      // réponses enregistrées et heure fixe (gare.rs), jamais de réseau
      await connecter(app);
      await composer(app);
      // l'enregistrement du changement de voie est celui de la voie 2
      if (scenario === "gare-change-de-voie") await api.gareDemarrer("2", true);
      else await app.basculerGare();
      await pause(scenario.startsWith("gare-hors-ligne") ? 9000 : 4000);
      return null;
    case "duree-affichage":
    case "duree-au-tableau":
      // 30 min, puis BINI ; « au-tableau » : la composition a changé depuis
      regler(app, 30, "bini");
      await connecter(app);
      await composer(app);
      await app.afficher();
      await libre(app);
      if (scenario === "duree-au-tableau") {
        app.affichage.selecteur("destination").definir(9);
        await app.composer();
      }
      return null;
    case "veille-tableau":
      // la vraie veille arrive au plus tôt après 1 min : BINI est envoyé, et
      // l'état publié est posé ici
      regler(app, 30, "bini");
      await connecter(app);
      await composer(app);
      await app.bini();
      await libre(app);
      app.majEtat({ ...app.etat, veille: { etat: "en_veille", montre: "bini", raison: null } });
      return null;
    case "parametres-veille":
      regler(app, 30, "bini");
      app.ouvrirParametres("connexion");
      app.maintenir.closest(".groupe-parametres")?.scrollIntoView({ block: "end" });
      return null;
    case "gare-apercu":
      await composer(app);
      await app.basculerGare();
      await pause(4000);
      return null;
    case "obsoletes-afficher":
    case "obsoletes-signaler":
    case "obsoletes-cacher":
    case "obsoletes-montrees":
      await composer(app);
      app.prefs.set("disposition.palettes_obsoletes", scenario === "obsoletes-montrees" ? "cacher" : scenario.slice("obsoletes-".length));
      app.affichage.selecteur("remarque").choisir(panneau().vue.obsoletes["remarque"]?.[0] ?? 0);
      app.liste.ouvrir(app.affichage.selecteur("categorie"), "");
      if (scenario === "obsoletes-montrees") app.liste.montrerCachees();
      return "liste";
    case "obsoletes-perso":
      // une palette valable marquée à la main, une obsolète rendue valable
      await composer(app);
      await app.changerObsolete("via1", 15);
      await app.changerObsolete("categorie", panneau().vue.obsoletes["categorie"]?.[0] ?? 0);
      app.liste.ouvrir(app.affichage.selecteur("categorie"), "");
      return "liste";
    case "obsoletes-retablir":
      await app.changerObsolete("via1", 15);
      await app.changerObsolete("via1", 16);
      app.ouvrirParametres("disposition");
      return null;
    case "bini-obsolete":
      // BINI strict : sa palette marquée à la main, bouton grisé
      await connecter(app);
      await composer(app);
      await app.changerObsolete("destination", panneau().vue.bini_palettes.find((v) => v.module === "destination")?.position ?? 0);
      return null;
    case "panneau-choix":
      app.ouvrirParametres("panneau");
      await pause(500);
      return null;
    case "panneau-plusieurs": {
      app.ouvrirParametres("panneau");
      // une voie avec deux types de tableau
      await choisirGare(app, "chur");
      const voie = app.choixTableau.element.querySelector<HTMLSelectElement>("select");
      if (voie) {
        voie.value = "9";
        voie.dispatchEvent(new Event("change"));
      }
      await pause(400);
      return null;
    }
    case "panneau-mot": {
      app.ouvrirParametres("panneau");
      // mot de la plaque inconnu pour cette gare : choisi à la main
      await choisirGare(app, "biel");
      const mot = app.choixTableau.element.querySelector<HTMLSelectElement>('select[id$="-mot"]');
      if (!mot) throw new Error("liste des mots absente");
      mot.value = "Gleis/Voie";
      mot.dispatchEvent(new Event("change"));
      await pause(400);
      return null;
    }
    case "panneau-refuse":
      app.ouvrirParametres("panneau");
      await choisirGare(app, "lausanne");
      return null;
    case "panneau-importe":
      app.ouvrirParametres("panneau");
      await choisirGare(app, "valb");
      return null;
    case "panneau-introuvable":
      // choix enregistré par outils/captures.ps1 : fichier absent
      return null;
    case "valbourg":
      await choisirTableau(app, (p) => p.id === "valbourg-5");
      await composerValbourg(app);
      await connecter(app);
      await accepterOrdre(app.afficher());
      await libre(app);
      return null;
    case "valbourg-ordre":
      await choisirTableau(app, (p) => p.id === "valbourg-5");
      await composerValbourg(app);
      await connecter(app);
      void app.afficher();
      await pause(400);
      return null;
    case "valbourg-liste":
      await choisirTableau(app, (p) => p.id === "valbourg-5");
      await composerValbourg(app);
      app.liste.ouvrir(app.affichage.selecteur("categorie"), "");
      return "liste";
    case "valbourg-modules":
      await choisirTableau(app, (p) => p.id === "valbourg-5");
      app.montrerVue("modules");
      await app.demarrer();
      await libre(app);
      return null;
  }
  return undefined;
}

async function assistantJusqua(app: App, page: number): Promise<void> {
  app.montrerVue("modules");
  // les étapes 03 à 05 n'existent qu'en direct sur le bus
  if (page > 1) app.modules.definirLiaison("modules");
  await app.demarrer();
  await libre(app);
  const m = app.modules;
  m.definirAdresse("7"); // destination (62 positions) : pas de renumérotation
  await app.palinc("lire");
  if (page === 1) return;
  m.definirNbPositions("62");
  await app.palinc("suivant"); // 01 -> 03 (un tour)
  await app.palinc("suivant"); // calibration démarrée
  if (page === 3) return;
  await app.palinc("pas");
  await app.palinc("suivant"); // 03 -> 04
  await app.palinc("pulse1");
  m.posCalib.value = "5";
  await app.palinc("suivant"); // palette enregistrée
  for (let i = 0; i < 9; i++) await app.palinc("pulse2");
  if (page === 4) return;
  await app.palinc("redemarrer"); // 04 -> 05
}

/** Mode développeur et pseudo-langue, sans relancer l'application. */
function basculerEnPseudo(app: App): void {
  app.prefs.set("avance.mode_developpeur", true);
  app.prefs.set("general.langue", "pseudo");
}

/** Textes coupés ou débordants (contrainte 8) : élément, texte, mesures. */
export function debordements(racine: ParentNode = document): string[] {
  const sortie: string[] = [];
  for (const el of racine.querySelectorAll<HTMLElement>("body *")) {
    if (el.closest("[hidden], canvas, svg, pre, .lecteur, .calque:not(:popover-open)")) continue;
    if (!el.offsetParent && getComputedStyle(el).position !== "fixed") continue;
    const st = getComputedStyle(el);
    const coupe = st.overflowX === "hidden" || st.overflowX === "clip" || st.textOverflow === "ellipsis";
    const texte = (el.textContent ?? "").trim().slice(0, 60);
    if (coupe && el.scrollWidth > el.clientWidth + 1 && texte) sortie.push(`coupé : <${el.tagName.toLowerCase()} class="${el.className}"> « ${texte} » (${el.scrollWidth} > ${el.clientWidth})`);
  }
  const app = document.getElementById("app");
  // promesse de la 0.8.1 : l'accueil tient dans la fenêtre
  const vue = document.getElementById("vue-affichage");
  if (vue && vue.scrollHeight > vue.clientHeight + 1) sortie.push(`accueil : défilement vertical (${vue.scrollHeight} > ${vue.clientHeight})`);
  if (app && app.scrollWidth > app.clientWidth + 1) sortie.push(`fenêtre : défilement horizontal (${app.scrollWidth} > ${app.clientWidth})`);
  return sortie;
}

function nomCalque(el: HTMLElement | null): string | null {
  if (!el) return null;
  return el.classList.contains("liste-palettes") ? "liste" : el.classList.contains("aide") ? "aide" : el.className;
}

interface EtatScenario {
  /** Calque qui doit être ouvert au moment de la capture (null : aucun). */
  attendu: string | null;
  /** Scénario arrêté par une erreur : l'image ne vaut rien. */
  erreur: string | null;
  /** Scénario joué jusqu'au bout : le script peut capturer. */
  pret: boolean;
}

/** Repères numérotés du mode d'emploi : l'élément que chaque clé montre. */
const REPERES: Record<string, (app: App) => Record<string, Element | null>> = {
  "guide-journal": (app) => {
    const a = app.affichage;
    return {
      vues: app.vues.element,
      "etat-connexion": app.etatLiaison,
      connecter: app.btConnecter,
      champs: a.compo.element,
      heure: a.btMaintenant,
      relu: a.relu.element,
      envoyer: a.btAfficher,
      bleu: a.btEffacer,
      bini: a.btBini,
      "comme-en-gare": a.suivi.bouton,
      "lire-etat": a.btEtat,
      journal: app.journal.element,
      "barre-etat": document.querySelector(".barre-etat"),
    };
  },
  "guide-modules-choisi": (app) => {
    const m = app.modules;
    return {
      // chemin vers les modules : dit par la barre d'état après l'étape 1
      chemin: app.resume,
      chercher: m.btChercher,
      "tableau-modules": m.element.querySelector(".liste-modules"),
      "ligne-choisie": m.corpsTable.querySelector('tr[aria-selected="true"]'),
      "valeurs-lues": m.infoModule,
      essais: m.posEssai.element.parentElement,
      reparer: m.btReparer,
      // la calibration commence par « Suivant » (étapes 3 et 4)
      calibrer: m.navigation.suivant,
    };
  },
};

/** Partie visible de chaque repère, [x, y, largeur, hauteur] en pixels de la
 *  page (outils/captures.ps1 ajoute la barre de titre). */
function reperes(app: App, scenario: string, fautes: string[]): Record<string, number[]> {
  const sortie: Record<string, number[]> = {};
  for (const [cle, el] of Object.entries(REPERES[scenario]?.(app) ?? {})) {
    const r = el?.getBoundingClientRect() ?? new DOMRect();
    let [g, h, d, b] = [Math.max(r.left, 0), Math.max(r.top, 0), Math.min(r.right, window.innerWidth), Math.min(r.bottom, window.innerHeight)];
    for (let p = el?.parentElement; p; p = p.parentElement) {
      if (getComputedStyle(p).overflowY === "visible") continue;
      const c = p.getBoundingClientRect();
      [g, h, d, b] = [Math.max(g, c.left), Math.max(h, c.top), Math.min(d, c.right), Math.min(b, c.bottom)];
    }
    if (d - g < 1 || b - h < 1) fautes.push(`repère « ${cle} » invisible`);
    else sortie[cle] = [g, h, d - g, b - h].map((x) => Math.round(x * window.devicePixelRatio));
  }
  return sortie;
}

function temoin(app: App, scenario: string, etat: EtatScenario): void {
  const ecrire = () => {
    const fautes = etat.pret ? debordements() : [];
    const places = etat.pret && REPERES[scenario] ? { reperes: reperes(app, scenario, fautes) } : {};
    void api
      .temoinCapture(
        JSON.stringify({
          scenario,
          pret: etat.pret,
          erreur: etat.erreur,
          // instant du chargement de la page : change si WebView2 la recharge
          // (outils/verifier_touches.ps1)
          chargement: performance.timeOrigin,
          vue: app.vue,
          parametres: app.parametres.ouverte(),
          assistant: app.assistant.ouverte() ? app.assistant.etape() : null,
          journal: app.journalOuvert,
          lignes: app.journal.contenu().split("\n").filter((l) => l).length,
          touches: app.touchesRecues,
          panneau: panneau().vue.id,
          // focus clavier dans la page (sans lui, aucune frappe n'arrive)
          focus: document.hasFocus(),
          calque: nomCalque(calqueOuvert()),
          attendu: etat.attendu,
          debordements: fautes,
          fenetre: [window.innerWidth, window.innerHeight],
          ...places,
        }),
      )
      .catch(() => undefined);
  };
  ecrire();
  window.setInterval(ecrire, 500);
}

export async function jouerCapture(app: App, scenario: string): Promise<void> {
  if (!app.d.simulateur) return;
  const etat: EtatScenario = { attendu: null, pret: false, erreur: null };
  temoin(app, scenario, etat);
  try {
    await jouer(app, scenario, etat);
    etat.pret = true;
  } catch (e) {
    etat.erreur = e instanceof Error ? e.message : String(e); // anomalie de captures.ps1
    throw e;
  }
}

/** Écrans du mode d'emploi seulement (outils/mode_emploi), montrés dans
 *  l'ordre où un débutant les rencontre. Renvoie le calque attendu. */
async function jouerGuide(app: App, etape: string): Promise<string | null> {
  const m = app.modules;
  const accepter = () => document.querySelector<HTMLButtonElement>("dialog[open] .pied button")?.click();
  const demande = async () => {
    while (!document.querySelector("dialog[open]")) await pause(100);
  };
  switch (etape) {
    case "panneau-aucun": // préférence écrite par outils/captures.ps1
      return null;
    case "connecte":
    case "journal":
      relecture(app, true);
      await connecter(app);
      if (etape === "connecte") return null;
      await composer(app);
      await app.afficher();
      await libre(app);
      return null;
    case "etat-journal":
      relecture(app);
      await connecter(app);
      await composer(app);
      await app.afficher();
      await libre(app);
      app.journal.vider();
      await app.lireEtat();
      await libre(app);
      return null;
    case "details":
      await composer(app);
      app.prefs.set("disposition.details_techniques", true);
      return null;
    case "liste-minute":
    case "liste-via1":
    case "liste-categorie":
      await composer(app);
      app.liste.ouvrir(app.affichage.selecteur(etape.slice("liste-".length)), "");
      return "liste";
  }
  if (etape.startsWith("parametres-")) {
    app.ouvrirParametres(etape.slice("parametres-".length));
    return null;
  }
  // nom inconnu : refusé, sinon l'image montrerait la fin de la calibration
  if (!/^(modules|calibrer)-/.test(etape)) throw new Error(`étape du mode d'emploi inconnue : ${etape}`);
  // modules, par le contrôleur, réglages justes
  app.montrerVue("modules");
  await app.demarrer();
  await libre(app);
  if (etape === "modules-demarre") return null;
  app.chercherModules();
  await pause(300);
  if (etape === "modules-en-recherche") return null;
  await libre(app);
  const ligne = () => m.element.querySelector<HTMLElement>('tr[data-adresse="7"]');
  for (let i = 0; i < 100 && !ligne(); i++) await pause(50);
  if (etape === "modules-huit") return null;
  ligne()?.click();
  m.champModule.value = "destination";
  m.champModule.dispatchEvent(new Event("change"));
  await app.palinc("lire");
  if (etape === "modules-choisi") return null;
  if (etape === "modules-aller") {
    m.posEssai.definir(12);
    await app.palinc("aller");
    await app.palinc("lire");
    return null;
  }
  if (etape === "modules-test-journal") {
    void app.palinc("tester");
    await pause(6000);
    return null;
  }
  await app.palinc("suivant");
  if (etape === "calibrer-tourner") return null;
  const calibration = app.palinc("suivant");
  await demande();
  if (etape === "calibrer-accord") return null;
  accepter();
  await calibration;
  await libre(app);
  if (etape === "calibrer-step") return null;
  await app.palinc("pas");
  await app.palinc("suivant");
  await app.palinc("pulse1");
  await app.palinc("pulse1");
  m.posCalib.value = "17";
  m.posCalib.dispatchEvent(new Event("input"));
  if (etape === "calibrer-palette") return null;
  const palette = app.palinc("suivant");
  await demande();
  if (etape === "calibrer-palette-accord") return null;
  accepter();
  await palette;
  await libre(app);
  for (let i = 0; i < 9; i++) await app.palinc("pulse2");
  if (etape === "calibrer-fin") return null;
  await app.palinc("suivant");
  return null;
}

async function jouer(app: App, scenario: string, etat: EtatScenario): Promise<void> {
  // un module dont le type et l'adresse sont justes n'a rien à réparer : la
  // demande d'accord n'existe que pour un module déréglé
  if (scenario === "guide-modules-reparer") {
    await jouer(app, "modules-reparer", etat);
    app.effacerStatut(); // chemin de la sauvegarde : entier dans la question
    return;
  }
  if (scenario.startsWith("guide-")) {
    etat.attendu = await jouerGuide(app, scenario.slice("guide-".length));
    return;
  }
  const calque = await jouerTableaux(app, scenario);
  if (calque !== undefined) {
    etat.attendu = calque;
    return;
  }
  let attendu: string | null = null;
  switch (scenario) {
    case "affichage":
    case "journal":
      await connecter(app);
      await composer(app);
      await app.afficher();
      break;
    case "relecture":
      relecture(app);
      await connecter(app);
      await composer(app);
      await app.afficher();
      await libre(app);
      await app.lireEtat();
      await libre(app);
      break;
    case "relecture-attente":
      // envoyé, pas encore relu : dit dans le panneau relu, nulle part ailleurs
      relecture(app);
      await connecter(app);
      await composer(app);
      await app.afficher();
      await libre(app);
      break;
    case "relecture-journal":
      // le cas le plus serré : trois tableaux, et le journal ouvert
      relecture(app);
      await connecter(app);
      await composer(app);
      await app.afficher();
      await app.lireEtat();
      await libre(app);
      app.basculerJournal(true);
      break;
    case "bini-relu":
      // BINI est relu tout seul après « Vérifier après », sans bloquer
      relecture(app, true);
      app.delai.definir(0); // ramené au plus court permis
      await connecter(app);
      await composer(app);
      await app.bini();
      for (let i = 0; i < 400 && !app.affichage.positionsRelues; i++) await pause(50);
      await libre(app);
      break;
    case "relecture-ecart":
      relecture(app);
      await connecter(app);
      await composer(app);
      await app.afficher();
      await libre(app);
      await api.simulateur("ecart");
      await app.lireEtat();
      await libre(app);
      break;
    case "occupe":
      // vérification après envoi : le fil série reste occupé ~13 s
      relecture(app, true);
      await connecter(app);
      await composer(app);
      void app.afficher();
      break;
    case "erreur":
      // mauvais format : le contrôleur simulé ne répond pas
      relecture(app);
      app.format.value = "8N1";
      await connecter(app);
      await app.lireEtat();
      await libre(app);
      break;
    case "deconnexion":
      // Déconnecter demandé : « Déconnecté », jamais « Liaison perdue »
      await connecter(app);
      await app.basculerConnexion();
      await libre(app);
      break;
    case "liaison-perdue":
      await connecter(app);
      await composer(app);
      await app.afficher();
      await libre(app);
      await api.simulateur("debrancher");
      await app.afficher();
      await libre(app);
      break;
    case "alerte":
      relecture(app);
      await api.simulateur("mode_test");
      await connecter(app);
      await composer(app);
      await app.afficher();
      await libre(app);
      break;
    case "liste":
      await composer(app);
      app.liste.ouvrir(app.affichage.selecteur("destination"), "");
      app.liste.taper("gen");
      attendu = "liste";
      break;
    case "liste-fermee":
      // régression : clic à côté de la liste, elle doit disparaître entièrement
      await composer(app);
      app.liste.ouvrir(app.affichage.selecteur("remarque"), "");
      await pause(300);
      document.body.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
      break;
    case "parametres":
      // page Paramètres (lot 4 : plus un calque), section Connexion
      await connecter(app);
      app.ouvrirParametres("connexion");
      break;
    case "parametres-ecart":
      // format différent de la valeur vérifiée (C14) : avertissement et retour
      app.format.value = "8N1";
      app.format.dispatchEvent(new Event("change"));
      app.ouvrirParametres("connexion");
      break;
    case "parametres-accessibilite":
      app.prefs.set("apparence.taille_texte", 110);
      app.ouvrirParametres("accessibilite");
      break;
    case "parametres-recherche": {
      app.ouvrirParametres("general");
      const r = document.querySelector<HTMLInputElement>("#recherche-parametres");
      if (r) {
        r.value = "journal";
        r.dispatchEvent(new Event("input"));
      }
      break;
    }
    case "parametres-confirmation":
      app.ouvrirParametres("general");
      document.querySelector<HTMLButtonElement>(".page-parametres .page-entete .bouton:last-child")?.click();
      await pause(300);
      break;
    case "maj-question":
      // qui a déjà un port enregistré : question posée par le bandeau
      await composer(app);
      app.maj.montrer({ question: true });
      break;
    case "maj-disponible":
    case "maj-telechargement":
    case "parametres-maj": {
      // jamais d'accès à Internet en capture : état montré tel quel
      const maj = { version: versionSuivante(app.d.version), notes: "Première nouveauté de cette version, en une phrase.\n\nDeuxième nouveauté, un peu plus longue, pour voir comment le texte passe à la ligne dans le bandeau." };
      await composer(app);
      if (scenario === "maj-telechargement") app.maj.montrer({ phase: "telechargement", maj, progression: { recu: 1_430_000, total: 2_570_000 } });
      else app.maj.montrer({ phase: "disponible", maj, reporte: scenario === "parametres-maj" });
      if (scenario === "parametres-maj") app.ouvrirParametres("mises_a_jour");
      else document.querySelector<HTMLDetailsElement>(".bandeau-maj details")?.toggleAttribute("open", true);
      break;
    }
    case "apropos":
      app.ouvrirParametres("apropos");
      break;
    case "avance-simulateur":
      // groupe sous la ligne de flottaison : amené à l'écran
      app.ouvrirParametres("avance");
      await pause(200);
      document.querySelector<HTMLElement>("[data-relance]")?.scrollIntoView({ block: "center" });
      await pause(300);
      break;
    case "licences":
      // visionneuse : licences tierces, chargées à la demande
      app.ouvrirParametres("apropos");
      document.querySelector<HTMLButtonElement>("[data-document=licences]")?.click();
      await pause(600);
      break;
    case "assistant-accueil":
    case "assistant-panneau":
    case "assistant-securite":
    case "assistant-connexion":
    case "assistant-fin":
      // assistant de démarrage, une capture par étape (jamais ouvert seul en capture)
      app.ouvrirAssistant(scenario.slice("assistant-".length));
      break;
    case "assistant-test":
    case "assistant-alerte":
    case "assistant-silence": {
      // test de la liaison en relecture : réponse du contrôleur simulé,
      // alerte (mode TEST) ou silence (mauvais format, comme « erreur ») ;
      // échec : port refermé, liste des ports de nouveau modifiable
      relecture(app);
      if (scenario === "assistant-alerte") await api.simulateur("mode_test");
      if (scenario === "assistant-silence") app.format.value = "8N1";
      app.ouvrirAssistant("connexion");
      document.querySelector<HTMLButtonElement>("#assistant-tester")?.click();
      await pause(300);
      await libre(app);
      await pause(300);
      break;
    }
    case "touches":
      // outils/verifier_touches.ps1 : relecture, connecté, composition prête
      relecture(app);
      await connecter(app);
      await composer(app);
      break;
    case "parametres-langue":
      // bascule à chaud, page Paramètres ouverte sur Apparence (page reconstruite)
      app.ouvrirParametres("apparence");
      basculerEnPseudo(app);
      await pause(300);
      break;
    case "aide":
      app.basculerAide();
      attendu = "aide";
      break;
    case "focus": {
      // La fenêtre capturée n'a pas le focus de Windows : l'anneau réel
      // (:focus-visible) n'est pas peint ; l'attribut le reproduit (base.css).
      await composer(app);
      const b = app.affichage.selecteur("via1").bouton;
      b.focus({ focusVisible: true } as FocusOptions);
      b.toggleAttribute("data-focus-capture", true);
      break;
    }
    case "apparence":
      await composer(app);
      app.ouvrirApparence();
      break;
    case "apparence-editeur":
      await composer(app);
      app.ouvrirApparence();
      app.pageApparence.creerDepuis("dracula");
      break;
    case "journal-langue":
      // lot 3 : messages du Rust au journal, statut et alerte, puis bascule
      // à chaud en pseudo-langue ; tout texte resté sans [crochets] a échappé
      // à la retraduction
      relecture(app);
      await api.simulateur("mode_test");
      await connecter(app);
      await composer(app);
      await app.afficher();
      await libre(app);
      await app.lireEtat();
      await libre(app);
      basculerEnPseudo(app);
      break;
    case "modules-langue":
      await assistantJusqua(app, 1);
      basculerEnPseudo(app);
      break;
    case "modules-00":
      app.montrerVue("modules");
      break;
    case "modules-01":
      await assistantJusqua(app, 1);
      break;
    case "modules-recherche":
    case "modules-reparer":
    case "modules-repare":
    case "modules-autres":
    case "modules-calibrer":
    case "modules-calibrer-04": {
      // Destination déréglée : type 40, adresse 012
      await api.simulateur("module_deregle");
      app.montrerVue("modules");
      await app.demarrer();
      await libre(app);
      app.chercherModules();
      await pause(300);
      await libre(app);
      const m = app.modules;
      // la liste arrive juste après la fin de l'opération
      const ligne = () => m.element.querySelector<HTMLElement>('tr[data-adresse="12"]');
      for (let i = 0; i < 100 && !ligne(); i++) await pause(50);
      ligne()?.click();
      m.champModule.value = "destination";
      m.champModule.dispatchEvent(new Event("change"));
      await app.palinc("lire");
      if (scenario === "modules-recherche") break;
      const fin = app.palinc("reparer");
      while (!document.querySelector("dialog[open]")) await pause(100);
      if (scenario === "modules-reparer") break;
      const accepter = () => document.querySelector<HTMLButtonElement>("dialog[open] .pied button")?.click();
      accepter();
      await fin;
      await libre(app);
      if (scenario === "modules-repare") break;
      if (scenario === "modules-autres") {
        m.autres.open = true;
        await app.palinc("sauvegarder");
        break;
      }
      // réglages déjà justes : fenêtre 03, puis demande de calibration
      await app.palinc("suivant");
      const calibrer = async () => {
        const suite = app.palinc("suivant");
        while (!document.querySelector("dialog[open]")) await pause(100);
        return suite;
      };
      const attente = calibrer();
      while (!document.querySelector("dialog[open]")) await pause(100);
      if (scenario === "modules-calibrer") break;
      accepter();
      await attente;
      await libre(app);
      await app.palinc("suivant");
      m.posCalib.value = "17";
      m.posCalib.dispatchEvent(new Event("input"));
      break;
    }
    case "modules-03":
      await assistantJusqua(app, 3);
      break;
    case "modules-04":
      await assistantJusqua(app, 4);
      break;
    case "modules-05":
      await assistantJusqua(app, 5);
      break;
  }
  etat.attendu = attendu;
}
