// Textes de l'interface. Une seule source : app/i18n/<langue>.json (le français
// est la référence ; le Rust lit les mêmes fichiers). Clés plates (« vue.modules »),
// paramètres {nom}, pluriels { "one": …, "other": … } choisis par
// Intl.PluralRules. Le contenu des palettes, les trames et les noms du protocole
// ne passent jamais par ici. Changer de langue ne relance rien : chaque vue a
// sa méthode traduire(), et ce qui vient du Rust est gardé en codes (Texte).

import fr from "../i18n/fr.json";

export type Cle = keyof typeof fr;
export type Params = Record<string, string | number>;
type Entree = string | Partial<Record<Intl.LDMLPluralRule, string>>;
export type Dictionnaire = Record<string, Entree>;

/** Langues de l'interface, la référence en premier (même liste que le Rust). */
export const LANGUES = ["fr", "de", "it", "en"] as const;
/** Langue retenue si aucune langue préférée de Windows n'est disponible. */
export const LANGUE_REPLI = "en";
/** Pseudo-langue du mode développeur (textes accentués et allongés). */
export const PSEUDO = "pseudo";

const fichiers = import.meta.glob<Dictionnaire>("../i18n/*.json", { eager: true, import: "default" });
const DICOS: Record<string, Dictionnaire> = {};
for (const [chemin, d] of Object.entries(fichiers)) DICOS[chemin.replace(/^.*\/|\.json$/g, "")] = d;
DICOS[PSEUDO] = pseudoLocaliser(fr as Dictionnaire);

let code = "fr";
let dico: Dictionnaire = fr;
let pluriels = new Intl.PluralRules("fr");

export function langue(): string {
  return code;
}

/** Locale à donner à Intl (la pseudo-langue suit les règles du français). */
export function locale(c = code): string {
  return c === PSEUDO ? "fr" : c;
}

/** Langues disponibles (code ISO 639-1), sans la pseudo-langue. */
export function langues(): string[] {
  return LANGUES.filter((l) => l in DICOS);
}

/** Nom d'une langue dans cette langue (« Deutsch »). */
export function nomLangue(c: string): string {
  const e = DICOS[c]?.["langue.nom"];
  return typeof e === "string" ? e : c;
}

/** Ajoute un dictionnaire (tests). */
export function ajouterLangue(c: string, d: Dictionnaire): void {
  DICOS[c] = d;
}

export function definirLangue(c: string): void {
  const d = DICOS[c];
  code = d ? c : "fr";
  dico = d ?? fr;
  pluriels = new Intl.PluralRules(locale());
  if (typeof document !== "undefined") document.documentElement.lang = locale();
}

/** Langue effective d'un choix des préférences : « systeme » (première
 *  langue préférée de Windows prise en charge, sinon l'anglais), un code, ou
 *  la pseudo-langue. Même règle que resoudre_langue côté Rust. */
export function resoudreLangue(choix: string, systeme: readonly string[]): string {
  if (choix === PSEUDO || (LANGUES as readonly string[]).includes(choix)) return choix;
  for (const l of systeme) {
    const primaire = (l.split(/[-_]/)[0] ?? "").toLowerCase();
    if ((LANGUES as readonly string[]).includes(primaire)) return primaire;
  }
  return LANGUE_REPLI;
}

/** Pseudo-localisation (+35 % environ, lettres accentuées, crochets qui
 *  montrent un texte coupé) : gabarits {..}, espaces et flèches de tête,
 *  points de suspension finaux conservés ; séparateurs et texte brut intacts. */
export function pseudoLocaliser(d: Dictionnaire): Dictionnaire {
  const ACCENTS: Record<string, string> = {
    a: "á", e: "é", i: "í", o: "ö", u: "ü", c: "ç", n: "ñ", y: "ý",
    A: "Å", E: "É", I: "Î", O: "Ø", U: "Ü", C: "Ç", N: "Ñ", Y: "Ý",
  };
  const accentuer = (s: string) => s.split(/(\{[^}]*\})/).map((p) => (p.startsWith("{") ? p : p.replace(/[a-zA-Z]/g, (ch) => ACCENTS[ch] ?? ch))).join("");
  const transformer = (s: string): string => {
    if (!/[A-Za-zÀ-ÿ]/.test(s.replace(/\{[^}]*\}/g, ""))) return s;
    const tete = /^\s*(?:->|<-)?\s*/.exec(s)?.[0] ?? "";
    const fin = /(\.\.\.|…)$/.exec(s)?.[0] ?? "";
    const coeur = s.slice(tete.length, s.length - fin.length);
    const ajout = Math.max(2, Math.round(coeur.replace(/\{[^}]*\}/g, "").length * 0.35));
    return `${tete}[${accentuer(coeur)}${"·".repeat(ajout)}]${fin}`;
  };
  const sortie: Dictionnaire = {};
  for (const [k, v] of Object.entries(d)) {
    // sans lettre hors gabarit (« {texte} », séparateurs) : inchangé par transformer
    if (typeof v === "string") sortie[k] = transformer(v);
    else sortie[k] = Object.fromEntries(Object.entries(v).map(([c, f]) => [c, transformer(f ?? "")]));
  }
  return sortie;
}

function gabarit(cle: string, p: Params): string {
  const e = dico[cle] ?? (fr as Dictionnaire)[cle];
  if (e === undefined) return cle;
  if (typeof e === "string") return e;
  const n = Number(p.n ?? 0);
  return e[pluriels.select(n)] ?? e.other ?? cle;
}

/** Texte d'une clé, paramètres remplacés, typographie de la langue appliquée. */
export function t(cle: Cle, p: Params = {}): string {
  return texte(cle, p);
}

/** Comme t(), pour une clé construite (codes de message, libellés par clé).
 *  La typographie s'applique au gabarit seul : un paramètre (trame, chemin,
 *  texte d'une palette, erreur du système) est inséré tel quel. `{nom:<12}` :
 *  aligné à gauche sur 12 caractères (journal technique, comme le Rust).
 *  Un paramètre qui finit par un point (« Langnau i.E. ») en fin de phrase
 *  n'en ajoute pas un deuxième. */
export function texte(cle: string, p: Params = {}): string {
  return typographie(gabarit(cle, p)).replace(/\{(\w+)(?::<(\d+))?\}/g, (tout, k: string, largeur: string | undefined, ici: number, phrase: string) => {
    if (!(k in p)) return tout;
    const v = String(p[k]);
    if (largeur) return v.padEnd(Number(largeur));
    return /[^.]\.$/.test(v) && /^\.(?!\.)/.test(phrase.slice(ici + tout.length)) ? v.slice(0, -1) : v;
  });
}

/** Message à clé venu du Rust (`Message` de message.rs) : paramètres texte
 *  (jamais traduits), nombres, messages imbriqués, listes à séparateur. */
export interface MessageCle {
  cle: string;
  params?: Record<string, ParamMessage>;
}
export interface ListeMessage {
  elements: ParamMessage[];
  /** Clé du séparateur (« liste.virgule »…) : il dépend de la langue. */
  sep: string;
}
export type ParamMessage = string | number | MessageCle | ListeMessage;

/** Texte d'un paramètre de message, dans la langue courante. */
export function traduireParam(v: ParamMessage): string {
  if (typeof v === "string") return v;
  if (typeof v === "number") return String(v);
  if ("elements" in v) return v.elements.map(traduireParam).join(texte(v.sep));
  return traduireMessage(v);
}

export function traduireMessage(m: MessageCle): string {
  const p: Params = {};
  for (const [k, v] of Object.entries(m.params ?? {})) p[k] = traduireParam(v);
  return texte(m.cle, p);
}

/** Valeur reçue du Rust : un message (objet à clé) ? */
export function estMessage(v: unknown): v is MessageCle {
  return typeof v === "object" && v !== null && typeof (v as { cle?: unknown }).cle === "string";
}

/** Texte gardé pour être rendu dans la langue courante, même après un
 *  changement de langue : un message à clé, ou un texte déjà final (erreur
 *  du système, chemin). */
export type Texte = string | MessageCle;

export function rendre(x: Texte): string {
  return typeof x === "string" ? x : traduireMessage(x);
}

/** Message de l'interface elle-même (clé vérifiée par tsc). */
export function m(cle: Cle, params?: Record<string, ParamMessage>): MessageCle {
  return params ? { cle, params } : { cle };
}

/** La clé existe-t-elle (dans la langue courante ou en français) ? */
export function existe(cle: string): boolean {
  return cle in dico || cle in (fr as Dictionnaire);
}

/** Unités jamais séparées de leur nombre (« 12 s », « 30 V », « {delai} s »),
 *  toutes langues. */
const UNITES = /([\d}]) (?=(?:ms|s|min|mA|V|mm|bauds|%)(?![\p{L}\d]))/gu;

/** Espaces insécables : nombre + unité (toutes langues) ; en français, fine
 *  avant ; ! ?, normale avant : et dans « ». */
export function typographie(s: string, c = code): string {
  const u = s.replace(UNITES, "$1 ");
  if (c !== "fr") return u;
  return u
    .replace(/ ([;!?])/g, " $1")
    .replace(/ :/g, " :")
    .replace(/« /g, "« ")
    .replace(/ »/g, " »");
}
