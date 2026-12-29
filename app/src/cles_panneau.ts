// Clés des préférences du tableau choisi et du suivi « Comme en gare »
// (app/preferences/schema.json, section « panneau »).

export const PREF_PANNEAU = "panneau.choisi";
/** Avec --simulateur : un choix à part, le vrai tableau n'est pas touché. */
export const PREF_PANNEAU_SIMULATEUR = "panneau.choisi_simulateur";
/** Compositions des tableaux autres que Sierre (la sienne : reglages.json). */
export const PREF_COMPOSITIONS = "panneau.compositions";
/** Dispositions supposées (ordre, nombre de palettes) acceptées : `cle_ordre`. */
export const PREF_ORDRES_CONFIRMES = "panneau.ordres_confirmes";
/** Palettes rendues obsolètes ou valables à la main, par tableau (Sierre comprise). */
export const PREF_OBSOLETES_PERSO = "panneau.obsoletes_perso";
/** Mot de la plaque de voie choisi à la main, par gare ; "" : sans mot. */
export const PREF_MOTS_VOIE = "panneau.mots_voie";
export const PREF_BINI_TERMINUS = "gare.bini_terminus";
