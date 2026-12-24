// Raccourcis clavier (lot 5) et touches du navigateur à neutraliser.
//
// `action` est une fonction pure (touche + contexte -> action ou rien), testée
// dans raccourcis.test.ts ; l'App exécute l'action par le VRAI contrôle (bouton
// actif et visible seulement), jamais par un chemin parallèle.
//
// Touches du navigateur : WebView2 recharge la page sur F5, Ctrl+R, Ctrl+Maj+R
// et Ctrl+F5 (mesuré : l'état de l'interface est perdu en pleine liaison, la
// barre d'état affichait ensuite 1200 bauds), et son menu contextuel propose
// Actualiser, Enregistrer sous, Imprimer. preventDefault suffit (vérifié sur la
// vraie fenêtre par outils/verifier_touches.ps1) ; le réglage WebView2
// AreBrowserAcceleratorKeysEnabled n'est pas utilisé (dépendance webview2-com
// et code COM en plus, effet « après la prochaine navigation » seulement).

import type { Cle } from "./i18n";

export type Action = "envoyer" | "lire" | "journal" | "parametres" | "aide" | "vue-affichage" | "vue-modules";

/** Touche bloquée sans action (navigateur) : `bloquer`. */
export type Resultat = Action | "bloquer" | null;

export interface Touche {
  key: string;
  code: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
  repeat: boolean;
}

export interface Contexte {
  /** Un <dialog> modal est ouvert (confirmation, éditeur, assistant). */
  dialogue: boolean;
  /** La liste des palettes est ouverte (elle reçoit la frappe). */
  liste: boolean;
  /** La page Paramètres est ouverte. */
  parametres: boolean;
}

/** Raccourcis : touches (syntaxe aria-keyshortcuts), touches affichées et
 *  libellé de l'action (aide, infobulles). */
export const RACCOURCIS: Readonly<Record<Action, { aria: string; touches: Cle; libelle: Cle }>> = {
  envoyer: { aria: "Control+Enter", touches: "raccourci.envoyer", libelle: "affichage.envoyer" },
  lire: { aria: "Control+L", touches: "raccourci.lire", libelle: "affichage.lire_etat" },
  journal: { aria: "Control+J", touches: "raccourci.journal", libelle: "raccourci.action.journal" },
  parametres: { aria: "Control+,", touches: "raccourci.parametres", libelle: "raccourci.action.parametres" },
  aide: { aria: "F1", touches: "raccourci.aide", libelle: "raccourci.action.aide" },
  "vue-affichage": { aria: "Control+1", touches: "raccourci.vue_affichage", libelle: "raccourci.action.vue_affichage" },
  "vue-modules": { aria: "Control+2", touches: "raccourci.vue_modules", libelle: "raccourci.action.vue_modules" },
};

/** Touches du navigateur : rechargement, recherche, impression, enregistrement,
 *  source, historique, F7 (navigation au curseur de Chromium). */
function navigateur(t: Touche): boolean {
  const k = t.key.length === 1 ? t.key.toLowerCase() : t.key;
  if (["F3", "F5", "F7", "BrowserRefresh", "BrowserBack", "BrowserForward", "BrowserSearch", "BrowserHome"].includes(k)) return true;
  if (t.altKey && !t.ctrlKey && (k === "ArrowLeft" || k === "ArrowRight" || k === "Home")) return true;
  return t.ctrlKey && !t.altKey && ["r", "f", "g", "p", "s", "u"].includes(k);
}

export function action(t: Touche, c: Contexte): Resultat {
  if (navigateur(t)) return "bloquer";
  if (t.repeat || t.metaKey || c.dialogue || c.liste) return null;
  // Ctrl seul (AltGr = Ctrl+Alt sur les claviers suisses et européens)
  const ctrl = t.ctrlKey && !t.altKey && !t.shiftKey;
  let a: Action | null = null;
  if (!t.ctrlKey && !t.altKey && !t.shiftKey && t.key === "F1") a = "aide";
  else if (ctrl) {
    // chiffres par position (AZERTY : « & » et « é » sans Maj), ou par
    // caractère quand la frappe n'a pas de code (clavier visuel, automates)
    if (t.code === "Digit1" || t.code === "Numpad1" || t.key === "1") a = "vue-affichage";
    else if (t.code === "Digit2" || t.code === "Numpad2" || t.key === "2") a = "vue-modules";
    else if (t.key === "Enter") a = "envoyer";
    else if (t.key === ",") a = "parametres";
    else if (t.key.toLowerCase() === "l") a = "lire";
    else if (t.key.toLowerCase() === "j") a = "journal";
  }
  // page Paramètres : la refermer et le journal, rien d'autre (elle couvre les vues)
  if (a && c.parametres && a !== "parametres" && a !== "journal") return null;
  return a;
}

/** Contrôle utilisable : actif, dans le document et dans aucune partie cachée. */
export function utilisable(el: HTMLElement | null | undefined): el is HTMLElement {
  if (!el || !el.isConnected || el.closest("[hidden]")) return false;
  return !(el instanceof HTMLButtonElement && el.disabled);
}

// Menu contextuel de WebView2 : désactivé partout (contextmenu annulé dans
// main.ts). Mesuré : sur une zone vide, Retour, Actualiser, Enregistrer sous,
// Imprimer ; dans un champ, Importer des mots de passe, Outils
// supplémentaires ; sur une sélection, Imprimer, Copier le lien à mettre en
// évidence. Copier, couper, coller restent au clavier (Ctrl+C, X, V).
