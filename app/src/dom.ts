// Construction du DOM sans innerHTML (repris de l'app de sauvegarde) : les
// textes reçus (journal, ports) sont toujours insérés comme texte. Aucun style
// en ligne : les tailles et couleurs viennent des feuilles (design system).

import { icone } from "./icones/icones";
import { typographie } from "./i18n";

export { icone } from "./icones/icones";
export type { Icone } from "./icones/icones";

type Child = Node | string | number | null | undefined | false;
type Props = Record<string, unknown>;

export function h<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  props: Props = {},
  ...children: Child[]
): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  for (const [key, value] of Object.entries(props)) {
    if (value === undefined || value === null || value === false) continue;
    if (key === "class") el.className = String(value);
    else if (key.startsWith("on") && typeof value === "function") {
      el.addEventListener(key.slice(2).toLowerCase(), value as EventListener);
    } else if (value === true) el.setAttribute(key, "");
    else if (key in el && key !== "list") (el as unknown as Record<string, unknown>)[key] = value;
    else el.setAttribute(key, String(value));
  }
  append(el, children);
  return el;
}

export function append(parent: Node, children: Child[]): void {
  for (const c of children) {
    if (c === null || c === undefined || c === false) continue;
    parent.appendChild(c instanceof Node ? c : document.createTextNode(String(c)));
  }
}

/** Clic d'un bouton qui envoie : le deuxième clic d'un double clic est ignoré.
 *  `detail` compte les clics selon le délai de Windows ; 0 au clavier. */
export function unClic(f: () => void): (e: MouseEvent) => void {
  return (e) => {
    if (e.detail < 2) f();
  };
}

/** Coupure aux sauts de paragraphe (« \n\n ») : un <p> par paragraphe. */
export function paragraphes(texte: string): HTMLParagraphElement[] {
  return texte.split("\n\n").map((p) => h("p", {}, typographie(p)));
}

/** Liste déroulante native habillée : <select> + chevron SVG du thème. */
export function deroulante(select: HTMLSelectElement, classe = ""): HTMLSpanElement {
  return h("span", { class: `deroulante ${classe}`.trim() }, select, icone("chevron_down", undefined, true));
}

export function option(valeur: string, texte = valeur): HTMLOptionElement {
  return h("option", { value: valeur }, texte);
}
