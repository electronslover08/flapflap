// Icônes SVG locales (Fluent UI System Icons, MIT : voir LICENCE.txt et
// SOURCE.md). Le tracé de chaque fichier svg/<nom>.svg est lu à la compilation
// (Vite, ?raw) ; chaque icône devient un <svg> en ligne, fill="currentColor" :
// elle prend la couleur du texte, donc du thème. Aucune police d'icônes.

const FICHIERS = import.meta.glob<string>("./svg/*.svg", { query: "?raw", import: "default", eager: true });

export const ICONES = [
  "accessibility",
  "add",
  "airplane_filled",
  "alert",
  "arrow_clockwise",
  "arrow_download",
  "arrow_reset",
  "arrow_sort_down_lines",
  "arrow_sync",
  "arrow_upload",
  "bed_filled",
  "checkmark",
  "checkmark_circle",
  "chevron_down",
  "chevron_right",
  "chevron_up",
  "circle",
  "clock",
  "code",
  "color",
  "copy",
  "dismiss",
  "document_text",
  "eraser",
  "error_circle",
  "folder_add",
  "folder_open",
  "food_filled",
  "full_screen_maximize",
  "full_screen_minimize",
  "info",
  "keyboard",
  "layout_row_two",
  "local_language",
  "location",
  "navigation",
  "open",
  "paint_brush",
  "plug_connected",
  "plug_disconnected",
  "prohibited",
  "question_circle",
  "search",
  "send",
  "settings",
  "shield_checkmark",
  "subtract",
  "text_font_size",
  "vehicle_bus_filled",
  "vehicle_car_filled",
  "vehicle_subway",
  "warning",
  "window_console",
  "wrench",
] as const;

export type Icone = (typeof ICONES)[number];

const TRACES = new Map<string, string>();
for (const [chemin, svg] of Object.entries(FICHIERS)) {
  const nom = /\/([a-z0-9_]+)\.svg$/.exec(chemin)?.[1];
  const d = /<path d="([^"]+)"/.exec(svg)?.[1];
  if (nom && d) TRACES.set(nom, d);
}

/** Tracé SVG d'une icône (viewBox 0 0 20 20). */
export function trace(nom: Icone): string {
  const d = TRACES.get(nom);
  if (!d) throw new Error(`icône absente : ${nom}`);
  return d;
}

const NS = "http://www.w3.org/2000/svg";

/** Icône décorative (aria-hidden) ou porteuse de sens si `titre` est donné. */
export function icone(nom: Icone, titre?: string, petite = false): SVGSVGElement {
  const svg = document.createElementNS(NS, "svg");
  svg.setAttribute("viewBox", "0 0 20 20");
  svg.setAttribute("class", petite ? "icone petite" : "icone");
  if (titre) {
    svg.setAttribute("role", "img");
    svg.setAttribute("aria-label", titre);
  } else svg.setAttribute("aria-hidden", "true");
  const p = document.createElementNS(NS, "path");
  p.setAttribute("d", trace(nom));
  svg.append(p);
  return svg;
}
