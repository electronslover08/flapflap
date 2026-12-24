// Confirmation intégrée (décision C12) : <dialog> modal du navigateur (focus
// piégé, Échap = annuler), thème et langue de l'application. Le focus part
// sur « Annuler » : une validation par Entrée n'efface rien par mégarde.

import { h, paragraphes } from "../dom";
import { t } from "../i18n";

export interface Confirmation {
  titre: string;
  /** Paragraphes séparés par une ligne vide. */
  message: string;
  /** Libellé du bouton qui confirme (l'action, pas « OK »). */
  action: string;
  /** Action destructrice : bouton d'action non accentué. */
  danger?: boolean;
}

export function confirmer(c: Confirmation): Promise<boolean> {
  return new Promise((resoudre) => {
    const titre = h("h2", { class: "sous-titre", id: "titre-confirmation" }, c.titre);
    const annuler = h("button", { type: "button", class: "bouton" }, t("commun.annuler"));
    const ok = h("button", { type: "button", class: c.danger ? "bouton" : "bouton accent" }, c.action);
    const dialogue = h(
      "dialog",
      { class: "dialogue", "aria-labelledby": "titre-confirmation", "aria-describedby": "texte-confirmation" },
      h("div", { class: "contenu" }, titre, h("div", { class: "colonne texte-long", id: "texte-confirmation" }, ...paragraphes(c.message))),
      h("div", { class: "pied" }, ok, annuler),
    );
    let reponse = false;
    const finir = (r: boolean) => {
      reponse = r;
      dialogue.close();
    };
    ok.addEventListener("click", () => finir(true));
    annuler.addEventListener("click", () => finir(false));
    dialogue.addEventListener("close", () => {
      dialogue.remove();
      resoudre(reponse);
    });
    document.body.append(dialogue);
    dialogue.showModal();
    annuler.focus();
  });
}
