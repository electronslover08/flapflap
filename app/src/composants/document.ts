// Visionneuse d'un document (lot 6 : mentions légales, licences tierces) :
// <dialog> modal intégré (C12), titre, contenu défilant, « Fermer ». Peut
// s'ouvrir par-dessus l'assistant (le dernier dialogue ouvert reçoit Échap).

import { h } from "../dom";
import { t } from "../i18n";
import { info } from "./infobulle";

let compteur = 0;

export function ouvrirDocument(titre: string, contenu: HTMLElement | Promise<HTMLElement>): HTMLDialogElement {
  const id = `titre-document-${++compteur}`;
  // focalisable : les flèches et Page suivante font défiler le texte
  const corps = h("div", { class: "contenu document-corps", tabindex: "0", "aria-labelledby": id }, h("p", { class: "secondaire" }, t("document.chargement")));
  const fermer = info(h("button", { type: "button", class: "bouton accent" }, t("commun.fermer")), "info.fermer");
  const dialogue = h(
    "dialog",
    { class: "dialogue document", "aria-labelledby": id },
    h("div", { class: "entete-document" }, h("h2", { class: "sous-titre", id }, titre)),
    corps,
    h("div", { class: "pied" }, fermer),
  );
  fermer.addEventListener("click", () => dialogue.close());
  dialogue.addEventListener("close", () => dialogue.remove());
  document.body.append(dialogue);
  dialogue.showModal();
  corps.focus();
  void Promise.resolve(contenu).then((c) => corps.replaceChildren(c));
  return dialogue;
}
