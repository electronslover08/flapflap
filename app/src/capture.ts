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
import { positionMinute, type Cle } from "./tables";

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
  for (const [cle, pos] of choix) app.affichage.selecteurs[cle].definir(pos);
  await app.composer();
}

async function connecter(app: App): Promise<void> {
  if (!app.etat.connecte) await app.basculerConnexion();
  await libre(app);
}

function relecture(app: App, verifier = false): void {
  app.liaisons.relecture.checked = true;
  app.changerLiaison(false);
  app.verifier.checked = verifier;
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
  /** Scénario joué jusqu'au bout : le script peut capturer. */
  pret: boolean;
}

function temoin(app: App, scenario: string, etat: EtatScenario): void {
  const ecrire = () =>
    void api
      .temoinCapture(
        JSON.stringify({
          scenario,
          pret: etat.pret,
          // instant du chargement de la page : change si WebView2 la recharge
          // (outils/verifier_touches.ps1)
          chargement: performance.timeOrigin,
          vue: app.vue,
          parametres: app.parametres.ouverte(),
          assistant: app.assistant.ouverte() ? app.assistant.etape() : null,
          journal: app.journalOuvert,
          lignes: app.journal.contenu().split("\n").filter((l) => l).length,
          touches: app.touchesRecues,
          // focus clavier dans la page (sans lui, aucune frappe n'arrive)
          focus: document.hasFocus(),
          calque: nomCalque(calqueOuvert()),
          attendu: etat.attendu,
          debordements: etat.pret ? debordements() : [],
          fenetre: [window.innerWidth, window.innerHeight],
        }),
      )
      .catch(() => undefined);
  ecrire();
  window.setInterval(ecrire, 500);
}

export async function jouerCapture(app: App, scenario: string): Promise<void> {
  if (!app.d.simulateur) return;
  const etat: EtatScenario = { attendu: null, pret: false };
  temoin(app, scenario, etat);
  await jouer(app, scenario, etat);
  etat.pret = true;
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
      app.liste.ouvrir(app.affichage.selecteurs[etape.slice("liste-".length) as Cle], "");
      return "liste";
  }
  if (etape.startsWith("parametres-")) {
    app.ouvrirParametres(etape.slice("parametres-".length));
    return null;
  }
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
  if (scenario.startsWith("guide-")) {
    etat.attendu = await jouerGuide(app, scenario.slice("guide-".length));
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
      app.liste.ouvrir(app.affichage.selecteurs.destination, "");
      app.liste.taper("gen");
      attendu = "liste";
      break;
    case "liste-fermee":
      // régression : clic à côté de la liste, elle doit disparaître entièrement
      await composer(app);
      app.liste.ouvrir(app.affichage.selecteurs.remarque, "");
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
      const maj = { version: "0.8.0", notes: "Première nouveauté de cette version, en une phrase.\n\nDeuxième nouveauté, un peu plus longue, pour voir comment le texte passe à la ligne dans le bandeau." };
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
      const b = app.affichage.selecteurs.via1.bouton;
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
