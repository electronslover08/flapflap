// Champ numérique avec boutons − / + (remplace ChampNombre de fia_gui.py) :
// une valeur tapée est ramenée dans [mini, maxi] (Entrée ou sortie du champ),
// une valeur illisible devient la valeur par défaut. Échap abandonne la saisie.

import { h, icone } from "../dom";
import { t } from "../i18n";
import { griser, info, type SourceInfo } from "./infobulle";

export interface ChampNombre {
  element: HTMLElement;
  input: HTMLInputElement;
  valeur(): number;
  definir(v: number): void;
  /** Grise le champ et ses boutons avec la raison, ou les rend utilisables. */
  griser(raison: SourceInfo | null): void;
  /** Noms des boutons − et + (changement de langue). */
  traduire(): void;
}

export function champNombre(options: {
  mini: number;
  maxi: number;
  defaut: number;
  valeur?: number;
  id?: string;
  etiquette?: string;
  chiffres?: number;
  auChangement?: (v: number) => void;
}): ChampNombre {
  const { mini, maxi, defaut, chiffres = 0 } = options;
  const format = (v: number) => (chiffres ? String(v).padStart(chiffres, "0") : String(v));
  const input = h("input", {
    type: "text",
    inputMode: "numeric",
    id: options.id,
    "aria-label": options.etiquette,
    spellcheck: false,
    value: format(options.valeur ?? defaut),
  });
  let derniere = options.valeur ?? defaut;
  const lire = (): number => {
    const v = Number.parseInt(input.value.trim(), 10);
    return Number.isNaN(v) ? defaut : Math.min(maxi, Math.max(mini, v));
  };
  const normaliser = (): number => {
    const v = lire();
    if (input.value !== format(v)) input.value = format(v);
    if (v !== derniere) {
      derniere = v;
      options.auChangement?.(v);
    }
    return v;
  };
  const pas = (delta: number) => {
    input.value = format(Math.min(maxi, Math.max(mini, lire() + delta)));
    normaliser();
  };
  const moins = h("button", { type: "button", tabIndex: -1, onclick: () => pas(-1) }, icone("subtract", undefined, true));
  const plus = h("button", { type: "button", tabIndex: -1, onclick: () => pas(1) }, icone("add", undefined, true));
  input.addEventListener("blur", normaliser);
  input.addEventListener("keydown", (e) => {
    if (e.key === "Enter") normaliser();
    else if (e.key === "Escape") input.value = format(derniere); // la touche fait aussi son effet ailleurs (fermer la page)
    else if (e.key === "ArrowUp") {
      e.preventDefault();
      pas(1);
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      pas(-1);
    }
  });
  info(moins, "info.moins");
  info(plus, "info.plus");
  const traduire = () => {
    moins.setAttribute("aria-label", t("nombre.moins"));
    plus.setAttribute("aria-label", t("nombre.plus"));
  };
  traduire();
  const element = h("span", { class: "nombre" }, input, moins, plus);
  return {
    element,
    input,
    valeur: normaliser,
    definir(v) {
      derniere = Math.min(maxi, Math.max(mini, v));
      input.value = format(derniere);
    },
    griser(raison) {
      input.disabled = raison !== null;
      griser(moins, raison);
      griser(plus, raison);
    },
    traduire,
  };
}
