// Description au survol, la même partout : l'infobulle du système (attribut
// `title`), qui se montre aussi sur un bouton inactif. Elle dit ce que le
// bouton FAIT, puis son raccourci ; sur un bouton grisé, elle dit pourquoi.
// Le nom accessible reste le libellé du bouton : la description n'est lue
// qu'une fois, après lui.
//
// La source du texte est gardée à côté de l'élément : `retraduireInfos` réécrit
// toutes les descriptions quand la langue change.

import { t, type Cle } from "../i18n";

/** Clé du dictionnaire, ou texte calculé au moment de l'écrire. */
export type SourceInfo = Cle | (() => string);

interface Info {
  source: SourceInfo;
  /** Touches du raccourci, ajoutées à la fin. */
  touches: Cle | null;
  /** Pourquoi le bouton est grisé (null : il est utilisable). */
  raison: SourceInfo | null;
}

const infos = new WeakMap<Element, Info>();

const lire = (s: SourceInfo): string => (typeof s === "function" ? s() : t(s));

function ecrire(el: HTMLElement, i: Info): void {
  if (i.raison !== null) {
    el.title = lire(i.raison);
    return;
  }
  const action = lire(i.source);
  el.title = i.touches ? t("raccourci.infobulle", { action, touches: t(i.touches) }) : action;
}

/** Donne sa description à un bouton (ou à tout autre contrôle). */
export function info<E extends HTMLElement>(el: E, source: SourceInfo, touches: Cle | null = null): E {
  const i: Info = { source, touches, raison: infos.get(el)?.raison ?? null };
  infos.set(el, i);
  el.dataset.info = "";
  ecrire(el, i);
  return el;
}

/** Grise un contrôle avec sa raison, ou le rend utilisable (null). */
export function griser(el: HTMLElement & { disabled: boolean }, raison: SourceInfo | null): void {
  el.disabled = raison !== null;
  const i = infos.get(el);
  if (!i) return;
  i.raison = raison;
  ecrire(el, i);
}

/** Réécrit une description calculée dont le résultat a changé. */
export function redecrire(el: HTMLElement): void {
  const i = infos.get(el);
  if (i) ecrire(el, i);
}

/** Changement de langue : toutes les descriptions sous `racine`. */
export function retraduireInfos(racine: ParentNode = document): void {
  for (const el of racine.querySelectorAll<HTMLElement>("[data-info]")) {
    const i = infos.get(el);
    if (i) ecrire(el, i);
  }
}
