//! Jeux de couleurs de l'interface (lot 2). Une seule source :
//! `app/apparence/jetons.json` (noms des jetons, paires de contraste) et
//! `app/apparence/jeux/*.json` (jeux fournis), lus ici et par le TypeScript.
//! Le Rust valide un jeu (fourni, personnalisé ou importé) et donne la couleur
//! de la fenêtre et de la barre de titre avant l'affichage ; le calcul des
//! couleurs dérivées et leur application sont faits par l'interface.
//! Les palettes du tableau ne dépendent jamais d'un jeu.

use crate::message::Message;
use crate::msg;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::sync::OnceLock;

const JETONS: &str = include_str!("../../../apparence/jetons.json");
const JEUX_FOURNIS: [&str; 4] = [
    include_str!("../../../apparence/jeux/windows-clair.json"),
    include_str!("../../../apparence/jeux/windows-sombre.json"),
    include_str!("../../../apparence/jeux/contraste-eleve.json"),
    include_str!("../../../apparence/jeux/dracula.json"),
];

/// En-tête d'un fichier de jeu (export / import).
pub const FORMAT_JEU: &str = "flapflap-jeu";
pub const VERSION_JEU: u64 = 1;
/// Jeux par défaut des modes clair et sombre.
pub const JEU_CLAIR: &str = "windows-clair";
pub const JEU_SOMBRE: &str = "windows-sombre";
/// Nom d'un jeu personnalisé : 1 à 40 caractères, sans caractère de contrôle.
pub const NOM_MAX: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Clair,
    Sombre,
}

/// Barre de titre : celle du système (jeux Windows) ou aux couleurs du jeu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Barre {
    Systeme,
    Jeu,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Jeu {
    pub format: &'static str,
    pub version: u64,
    pub id: String,
    /// Nom donné par l'utilisateur (jeux personnalisés) ; les jeux fournis sont
    /// nommés par l'interface (clé `jeu.<id>`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nom: Option<String>,
    pub mode: Mode,
    pub barre: Barre,
    pub ombre_opacite: f64,
    pub couleurs: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Paire {
    pub avant: String,
    pub fond: String,
    pub minimum: f64,
}

#[derive(Deserialize)]
struct DefJeton {
    nom: String,
}

#[derive(Deserialize)]
struct Definitions {
    jetons: Vec<DefJeton>,
    contrastes: Vec<Paire>,
}

fn definitions() -> &'static (Vec<String>, Vec<Paire>) {
    static D: OnceLock<(Vec<String>, Vec<Paire>)> = OnceLock::new();
    D.get_or_init(|| {
        let d: Definitions = serde_json::from_str(JETONS).expect("app/apparence/jetons.json illisible");
        (d.jetons.into_iter().map(|j| j.nom).collect(), d.contrastes)
    })
}

/// Noms des jetons de couleur, dans l'ordre de jetons.json.
pub fn noms_jetons() -> &'static [String] {
    &definitions().0
}

/// Paires (texte, fond) dont le contraste est contrôlé.
pub fn contrastes() -> &'static [Paire] {
    &definitions().1
}

/// Jeux fournis avec l'application (validés au premier appel).
pub fn jeux_fournis() -> &'static [Jeu] {
    static J: OnceLock<Vec<Jeu>> = OnceLock::new();
    J.get_or_init(|| {
        JEUX_FOURNIS
            .iter()
            .map(|t| {
                let v: Value = serde_json::from_str(t).expect("jeu fourni illisible");
                valider_jeu(&v).unwrap_or_else(|e| panic!("jeu fourni invalide : {e:?}"))
            })
            .collect()
    })
}

pub fn jeu_fourni(id: &str) -> Option<&'static Jeu> {
    jeux_fournis().iter().find(|j| j.id == id)
}

/// « #RRGGBB » (6 chiffres hexadécimaux).
pub fn est_hex(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

/// Identifiant d'un jeu : 1 à 40 caractères a-z, 0-9, « - ».
pub fn est_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 40 && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Composantes d'une couleur « #RRGGBB » validée.
pub fn rvb(hex: &str) -> (u8, u8, u8) {
    let c = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0);
    (c(1), c(3), c(5))
}

/// Rapport de contraste WCAG 2.x (même formule que l'interface).
pub fn contraste(a: &str, b: &str) -> f64 {
    let lum = |h: &str| {
        let (r, g, b) = rvb(h);
        let l = |x: u8| {
            let x = f64::from(x) / 255.0;
            if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * l(r) + 0.7152 * l(g) + 0.0722 * l(b)
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

fn texte(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        autre => autre.to_string(),
    }
}

/// Validation complète d'un jeu (fourni, personnalisé ou importé) : toutes les
/// erreurs sont rendues (refus motivé), aucune n'est corrigée en silence.
pub fn valider_jeu(v: &Value) -> Result<Jeu, Vec<Message>> {
    let mut erreurs = Vec::new();
    let Some(o) = v.as_object() else {
        return Err(vec![msg!("theme.erreur.objet")]);
    };
    let champ = |nom: &str| o.get(nom);
    match champ("format").and_then(Value::as_str) {
        Some(FORMAT_JEU) => {}
        _ => erreurs.push(msg!("theme.erreur.format", attendu = FORMAT_JEU)),
    }
    match champ("version").and_then(Value::as_u64) {
        Some(VERSION_JEU) => {}
        Some(n) if n > VERSION_JEU => erreurs.push(msg!("theme.erreur.version_future", version = n as i64)),
        _ => erreurs.push(msg!("theme.erreur.version")),
    }
    let id = champ("id").and_then(Value::as_str).unwrap_or("");
    if !est_id(id) {
        erreurs.push(msg!("theme.erreur.id", valeur = champ("id").map(texte).unwrap_or_default()));
    }
    let nom = match champ("nom") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if !s.trim().is_empty() && s.chars().count() <= NOM_MAX && !s.chars().any(char::is_control) => {
            Some(s.trim().to_owned())
        }
        Some(_) => {
            erreurs.push(msg!("theme.erreur.nom", max = NOM_MAX));
            None
        }
    };
    let mode = champ("mode").cloned().and_then(|m| serde_json::from_value::<Mode>(m).ok());
    if mode.is_none() {
        erreurs.push(msg!("theme.erreur.mode"));
    }
    let barre = champ("barre").cloned().and_then(|m| serde_json::from_value::<Barre>(m).ok());
    if barre.is_none() {
        erreurs.push(msg!("theme.erreur.barre"));
    }
    let ombre = champ("ombre_opacite").and_then(Value::as_f64).filter(|x| (0.0..=1.0).contains(x));
    if ombre.is_none() {
        erreurs.push(msg!("theme.erreur.ombre"));
    }
    for cle in o.keys() {
        if !cle.starts_with('_') && !["format", "version", "id", "nom", "mode", "barre", "ombre_opacite", "couleurs"].contains(&cle.as_str()) {
            erreurs.push(msg!("theme.erreur.champ_inconnu", champ = cle));
        }
    }
    let vide = Map::new();
    let couleurs_brutes = match champ("couleurs") {
        Some(Value::Object(c)) => c,
        _ => {
            erreurs.push(msg!("theme.erreur.couleurs"));
            &vide
        }
    };
    let mut couleurs = BTreeMap::new();
    for nom_jeton in noms_jetons() {
        match couleurs_brutes.get(nom_jeton) {
            Some(Value::String(s)) if est_hex(s) => {
                couleurs.insert(nom_jeton.clone(), s.to_ascii_lowercase());
            }
            Some(autre) => erreurs.push(msg!("theme.erreur.couleur", jeton = nom_jeton, valeur = texte(autre))),
            None => erreurs.push(msg!("theme.erreur.jeton_manquant", jeton = nom_jeton)),
        }
    }
    for cle in couleurs_brutes.keys() {
        if !noms_jetons().contains(cle) {
            erreurs.push(msg!("theme.erreur.jeton_inconnu", jeton = cle));
        }
    }
    match (erreurs.is_empty(), mode, barre, ombre) {
        (true, Some(mode), Some(barre), Some(ombre_opacite)) => Ok(Jeu {
            format: FORMAT_JEU,
            version: VERSION_JEU,
            id: id.to_owned(),
            nom,
            mode,
            barre,
            ombre_opacite,
            couleurs,
        }),
        _ => Err(erreurs),
    }
}

/// Jeu actif d'un mode : fourni ou personnalisé (repli sur le jeu Windows).
pub fn jeu_actif<'a>(id: &str, mode: Mode, perso: &'a [Jeu]) -> &'a Jeu
where
    'static: 'a,
{
    perso
        .iter()
        .find(|j| j.id == id)
        .or_else(|| jeu_fourni(id))
        .unwrap_or_else(|| jeu_fourni(if mode == Mode::Clair { JEU_CLAIR } else { JEU_SOMBRE }).expect("jeux Windows fournis"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn jeux_fournis_complets_et_lisibles() {
        let ids: Vec<&str> = jeux_fournis().iter().map(|j| j.id.as_str()).collect();
        assert_eq!(ids, ["windows-clair", "windows-sombre", "contraste-eleve", "dracula"]);
        for j in jeux_fournis() {
            assert_eq!(j.couleurs.len(), noms_jetons().len(), "{}", j.id);
        }
        assert_eq!(noms_jetons().len(), 46);
    }

    #[test]
    fn jeux_fournis_passent_tous_les_contrastes() {
        for j in jeux_fournis() {
            for p in contrastes() {
                let r = contraste(&j.couleurs[&p.avant], &j.couleurs[&p.fond]);
                assert!(r >= p.minimum, "{} : {} sur {} = {r:.2} < {}", j.id, p.avant, p.fond, p.minimum);
            }
        }
    }

    #[test]
    fn contraste_valeurs_connues() {
        assert!((contraste("#000000", "#ffffff") - 21.0).abs() < 1e-9);
        assert!((contraste("#767676", "#ffffff") - 4.54).abs() < 0.01);
    }

    #[test]
    fn jeu_invalide_refus_motive() {
        let mut v = serde_json::to_value(jeu_fourni("dracula").unwrap()).unwrap();
        v["id"] = json!("Mon Jeu!");
        v["couleurs"]["fond"] = json!("rouge");
        v["couleurs"].as_object_mut().unwrap().remove("texte");
        v["couleurs"]["inconnu"] = json!("#000000");
        v["version"] = json!(2);
        let e = valider_jeu(&v).unwrap_err();
        let cles: Vec<&str> = e.iter().map(|m| m.cle.as_str()).collect();
        assert_eq!(
            cles,
            ["theme.erreur.version_future", "theme.erreur.id", "theme.erreur.couleur", "theme.erreur.jeton_manquant", "theme.erreur.jeton_inconnu"]
        );
        assert!(valider_jeu(&json!([1, 2])).is_err());
    }

    #[test]
    fn aller_retour_export_import() {
        let mut j = jeu_fourni("windows-sombre").unwrap().clone();
        j.id = "mon-jeu".into();
        j.nom = Some("Mon jeu".into());
        let v = serde_json::to_value(&j).unwrap();
        assert_eq!(v["format"], "flapflap-jeu");
        assert_eq!(valider_jeu(&v).unwrap(), j);
    }

    #[test]
    fn jeu_actif_avec_repli() {
        assert_eq!(jeu_actif("dracula", Mode::Sombre, &[]).id, "dracula");
        assert_eq!(jeu_actif("inexistant", Mode::Clair, &[]).id, "windows-clair");
        assert_eq!(jeu_actif("inexistant", Mode::Sombre, &[]).id, "windows-sombre");
    }
}
