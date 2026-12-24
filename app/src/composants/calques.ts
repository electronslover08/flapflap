// Calques posés sur la fenêtre : panneau Paramètres, menu « Vue », aide,
// liste des palettes. Un seul ouvert à la fois (comme l'interface Python) ;
// un clic ailleurs que sur le calque ou son bouton le ferme, Échap aussi.
// Les menus et listes sont des popovers « manual » : couche supérieure du
// navigateur, positionnés ici en coordonnées de la fenêtre.

interface Ouvert {
  element: HTMLElement;
  declencheur: HTMLElement | null;
  aLaFermeture: (() => void) | undefined;
}

let ouvert: Ouvert | null = null;

export function calqueOuvert(): HTMLElement | null {
  return ouvert?.element ?? null;
}

export function ouvrirCalque(element: HTMLElement, declencheur: HTMLElement | null, aLaFermeture?: () => void): void {
  fermerCalque();
  ouvert = { element, declencheur, aLaFermeture };
  if (element.popover && element.showPopover) element.showPopover();
  else element.hidden = false;
  declencheur?.setAttribute("aria-expanded", "true");
}

export function fermerCalque(): void {
  const o = ouvert;
  if (!o) return;
  ouvert = null;
  if (o.element.popover && o.element.hidePopover) {
    if (o.element.matches(":popover-open")) o.element.hidePopover();
  } else o.element.hidden = true;
  o.declencheur?.setAttribute("aria-expanded", "false");
  o.aLaFermeture?.();
}

/** Pose un calque sous (ou au-dessus de) un élément, sans sortir de la fenêtre. */
export function placerSous(calque: HTMLElement, ancre: HTMLElement, decalage = 4, hautMin = 8): void {
  const a = ancre.getBoundingClientRect();
  const c = calque.getBoundingClientRect();
  let y = a.bottom + decalage;
  if (y + c.height > window.innerHeight - 8) y = Math.max(hautMin, a.top - decalage - c.height);
  const x = Math.max(8, Math.min(a.left, window.innerWidth - c.width - 8));
  calque.style.left = `${x}px`;
  calque.style.top = `${Math.max(hautMin, y)}px`;
}

/** Bas de l'en-tête de la fenêtre : les listes ne le recouvrent pas. */
export function basEntete(): number {
  return (document.querySelector(".barre")?.getBoundingClientRect().bottom ?? 0) + 4;
}

document.addEventListener(
  "pointerdown",
  (e) => {
    if (!ouvert) return;
    const cible = e.target as Node;
    if (ouvert.element.contains(cible) || ouvert.declencheur?.contains(cible)) return;
    fermerCalque();
  },
  true,
);

document.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && ouvert && !e.defaultPrevented) {
    const d = ouvert.declencheur;
    fermerCalque();
    d?.focus();
  }
});
