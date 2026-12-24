// Recherche dans la liste des palettes : « laus » trouve Lausanne, sans
// accents ni majuscules. Portage de _normaliser (fia_flapflap.py) et
// filtrer_entrees (fia_gui.py), vérifié par les cas Python.

import type { Entree } from "../tables";

/** Sans accents, minuscules, espaces simples (comme F._normaliser). */
export function normaliser(texte: string): string {
  return texte
    .normalize("NFKD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .split(/\s+/)
    .filter((m) => m !== "")
    .join(" ");
}

/** Ordre : mot identique, puis début de mot, puis le reste (« 1 » donne 1 avant 10). */
export function filtrerEntrees(entrees: readonly Entree[], requete: string): Entree[] {
  const q = normaliser(requete);
  if (!q) return [...entrees];
  const exacts: Entree[] = [];
  const debuts: Entree[] = [];
  const autres: Entree[] = [];
  for (const e of entrees) {
    const mots = e.recherche.split(" ");
    if (q === e.recherche || mots.includes(q)) exacts.push(e);
    else if (e.recherche.startsWith(q) || mots.some((m) => m.startsWith(q))) debuts.push(e);
    else if (e.recherche.includes(q)) autres.push(e);
  }
  return [...exacts, ...debuts, ...autres];
}
