// Barre d'état : ce qui y monte depuis le journal, et le résumé d'une alerte.

import { estMessage, type Texte } from "./i18n";
import type { Niveau } from "./types";

/** Déconnexion demandée ou liaison perdue, d'un état du fil série au suivant.
 *  Toute opération publie d'abord « occupé » (encore connecté) : le drapeau
 *  « demandée » doit survivre à cet état intermédiaire (défaut du lot 1 :
 *  « Déconnecter » affichait « Liaison perdue »). Il est consommé par la
 *  déconnexion observée, ou oublié si l'opération finit encore connectée. */
export function suiviDeconnexion(
  etaitConnecte: boolean,
  e: { connecte: boolean; occupe: boolean },
  demandee: boolean,
  perdue: boolean,
): { demandee: boolean; perdue: boolean } {
  if (etaitConnecte && !e.connecte) return { demandee: false, perdue: !demandee };
  if (e.connecte) return { demandee: demandee && e.occupe, perdue: false };
  return { demandee, perdue };
}

/** Action proposée à côté d'un message de la barre d'état (lot 5). */
export type ActionStatut = "actualiser_ports" | "connexion" | "reconnecter" | "aide" | "panneau";

const ACTIONS: Readonly<Record<string, ActionStatut>> = {
  "ports.aucun_detecte": "actualiser_ports",
  "ports.absent_journal": "actualiser_ports",
  "service.choisir_port": "connexion",
  "service.ouverture_impossible": "connexion",
  "service.pas_de_reponse": "connexion",
  "service.liaison_perdue": "reconnecter",
  "panneau.introuvable": "panneau",
  "panneau.r4_different": "panneau",
  "panneau.r4_longueur": "panneau",
  "cotapi.alerte.test": "aide",
  "cotapi.alerte.transmission": "connexion",
  "cotapi.alerte.parite": "connexion",
  "cotapi.alerte.trame": "connexion",
};

/** Action d'un message, par sa clé (« service.alerte » : celle de l'alerte
 *  qu'il contient) ; un texte sans clé n'en a pas. */
export function actionStatut(x: Texte | undefined): ActionStatut | null {
  if (!x || !estMessage(x)) return null;
  const interne = x.cle === "service.alerte" ? x.params?.alerte : undefined;
  return ACTIONS[estMessage(interne) ? interne.cle : x.cle] ?? null;
}

/** Début d'une alerte (jusqu'au premier deux-points suivi d'une espace :
 *  « x : y » en français, avec espace insécable ou non, « x: y » ailleurs ;
 *  ou jusqu'à la première parenthèse : « mode TEST (interrupteur…) »), pour
 *  la barre d'état ; le détail reste en infobulle et au journal (K4). */
export function resumeAlerte(texte: string, longueur = 90): string {
  const x = (texte.split(/[\s\u00a0\u202f]?:\s|\s\(/)[0] ?? texte).trim();
  return x.length <= longueur ? x : `${x.slice(0, longueur - 1)}…`;
}

/** Première phrase d'un message, pour la barre d'état (K4 : statuts courts,
 *  détail au journal et en info-bulle). Coupe après . ! ? suivi d'une
 *  majuscule : « (doc. 0100.054.03 §2.6) » ou « Pos. 61 » ne coupent pas. */
export function premierePhrase(texte: string): string {
  return (texte.split(/(?<=[.!?])\s+(?=\p{Lu})/u)[0] ?? texte).trim();
}

/** Une ligne du journal va-t-elle aussi dans la barre d'état ? Les lignes de
 *  détail (indentées : décodage, trames) restent au journal seul (V10). */
export function pourStatut(texte: string, niveau: Niveau): boolean {
  return niveau !== "octets" && !/^\s/.test(texte);
}
