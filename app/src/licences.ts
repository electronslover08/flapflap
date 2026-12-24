// Licences tierces : textes générés par outils/generer_licences.py
// (app/licences/*.txt), chargés à la demande.

export type Licences = "rust" | "javascript" | "autres";

export const LICENCES: readonly Licences[] = ["rust", "javascript", "autres"];

const licences = import.meta.glob<string>("../licences/*.txt", { query: "?raw", import: "default" });

/** Texte brut, en anglais (textes officiels des licences). */
export async function texteLicences(l: Licences): Promise<string> {
  const charger = licences[`../licences/${l}.txt`];
  return charger ? charger() : "";
}
