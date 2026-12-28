// Questions intégrées (décision C12) : <dialog> modal du navigateur (focus
// piégé), thème et langue de l'application. Échap ne répond à aucune question :
// il la ferme (`null`). Une confirmation met le focus sur « Annuler » : une
// validation par Entrée n'efface rien par mégarde.

import { h, paragraphes } from "../dom";
import { t } from "../i18n";
import { info, type SourceInfo } from "./infobulle";

export interface Reponse {
  /** L'action, pas « OK ». */
  libelle: string;
  /** Description du bouton au survol : ce qui se passe après le clic. */
  info: SourceInfo;
  accent?: boolean;
}

export interface Question {
  titre: string;
  /** Paragraphes séparés par une ligne vide. */
  message: string;
  reponses: readonly Reponse[];
  /** Rang de la réponse qui reçoit le focus. */
  focus: number;
}

export interface Confirmation {
  titre: string;
  /** Paragraphes séparés par une ligne vide. */
  message: string;
  /** Libellé du bouton qui confirme (l'action, pas « OK »). */
  action: string;
  /** Description de ce bouton au survol : ce qui se passe après le clic. */
  info: SourceInfo;
  /** Action destructrice : bouton d'action non accentué. */
  danger?: boolean;
}

/** Échap pour le dialogue du dessus, où que soit le focus ; renvoie de quoi ne
 *  plus l'écouter. Le navigateur seul ne suffit pas : sans clic entre deux
 *  Échap, il ferme d'un coup deux dialogues empilés, sans demander. */
export function surEchap(dialogue: HTMLDialogElement, f: (e: KeyboardEvent) => void): () => void {
  const ecoute = (e: KeyboardEvent) => {
    if (e.key === "Escape" && [...document.querySelectorAll("dialog[open]")].at(-1) === dialogue) f(e);
  };
  window.addEventListener("keydown", ecoute, true);
  return () => window.removeEventListener("keydown", ecoute, true);
}

/** Rang de la réponse choisie ; `null` : fermée sans répondre (Échap). */
export function demander(q: Question): Promise<number | null> {
  return new Promise((resoudre) => {
    const titre = h("h2", { class: "sous-titre", id: "titre-confirmation" }, q.titre);
    const boutons = q.reponses.map((r) => info(h("button", { type: "button", class: r.accent ? "bouton accent" : "bouton" }, r.libelle), r.info));
    const dialogue = h(
      "dialog",
      { class: "dialogue confirmation", "aria-labelledby": "titre-confirmation", "aria-describedby": "texte-confirmation" },
      h("div", { class: "contenu" }, titre, h("div", { class: "colonne texte-long", id: "texte-confirmation" }, ...paragraphes(q.message))),
      h("div", { class: "pied" }, ...boutons),
    );
    let reponse: number | null = null;
    boutons.forEach((b, i) =>
      b.addEventListener("click", () => {
        reponse = i;
        dialogue.close();
      }),
    );
    const oublier = surEchap(dialogue, (e) => {
      e.preventDefault();
      dialogue.close();
    });
    dialogue.addEventListener("close", () => {
      oublier();
      dialogue.remove();
      resoudre(reponse);
    });
    document.body.append(dialogue);
    dialogue.showModal();
    boutons[q.focus]?.focus();
  });
}

export async function confirmer(c: Confirmation): Promise<boolean> {
  const r = await demander({
    titre: c.titre,
    message: c.message,
    reponses: [
      { libelle: c.action, info: c.info, accent: !c.danger },
      { libelle: t("commun.annuler"), info: "info.annuler" },
    ],
    focus: 1,
  });
  return r === 0;
}
