//! Réglages et composition gardés d'un lancement à l'autre, dans le MÊME
//! fichier que l'interface Python : `%APPDATA%\FlapFlap\reglages.json`
//! (`~/.config/flapflap/` hors Windows), schéma version 1, sans clé en plus.
//! Les deux applications lisent ainsi la même composition et le même port.
//!
//! Portage de `valider_reglages`, `charger_reglages` et `ecrire_reglages`
//! (fia_gui.py) : une valeur invalide est remplacée par sa valeur par défaut et
//! signalée (même message), les autres sont gardées ; un fichier illisible ou
//! corrompu donne les valeurs par défaut et une erreur, jamais une panique.

use serde::ser::SerializeMap;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::cotapi::ADRESSE_DEFAUT;
use crate::message::Message;
use crate::msg;
use crate::tables::{champs, POSITION_ABSENTE};

pub const VERSION_REGLAGES: u32 = 1;
pub const DELAI_VERIF: u32 = 13;
pub const DELAI_VERIF_MIN: u32 = 12;
pub const DELAI_VERIF_MAX: u32 = 60;
/// Écriture 1 s après la dernière modification.
pub const DELAI_SAUVEGARDE_MS: u64 = 1000;

const LIAISONS: [&str; 2] = ["envoi_seul", "relecture"];
const THEMES: [&str; 3] = ["system", "light", "dark"];

/// Position choisie par module (None : neutre, -1 : module absent), dans
/// l'ordre des modules du message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Composition(pub Vec<(String, Option<i32>)>);

impl Default for Composition {
    fn default() -> Self {
        Composition(champs().iter().map(|c| (c.cle.clone(), None)).collect())
    }
}

impl Composition {
    pub fn get(&self, cle: &str) -> Option<i32> {
        self.0.iter().find(|(k, _)| k == cle).and_then(|(_, v)| *v)
    }

    fn definir(&mut self, cle: &str, v: Option<i32>) {
        if let Some(e) = self.0.iter_mut().find(|(k, _)| k == cle) {
            e.1 = v;
        }
    }
}

impl Serialize for Composition {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut m = s.serialize_map(Some(self.0.len()))?;
        for (k, v) in &self.0 {
            m.serialize_entry(k, v)?;
        }
        m.end()
    }
}

impl<'de> Deserialize<'de> for Composition {
    /// Lecture tolérante (l'interface envoie un objet) : validée ensuite.
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let brut = Value::deserialize(d)?;
        let mut erreurs = Vec::new();
        Ok(valider_composition(Some(&brut), &mut erreurs))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reglages {
    pub version: u32,
    pub port: String,
    /// « envoi_seul » ou « relecture ».
    pub liaison: String,
    pub adresse: u8,
    pub delai_verif: u32,
    pub maintenir: bool,
    /// « system », « light » ou « dark ».
    pub theme: String,
    pub journal_ouvert: bool,
    pub composition: Composition,
}

impl Default for Reglages {
    fn default() -> Self {
        Reglages {
            version: VERSION_REGLAGES,
            port: String::new(),
            liaison: "envoi_seul".into(),
            adresse: ADRESSE_DEFAUT,
            delai_verif: DELAI_VERIF,
            maintenir: true,
            theme: "system".into(),
            journal_ouvert: false,
            composition: Composition::default(),
        }
    }
}

/// `repr()` Python d'une valeur JSON (messages identiques à fia_gui.py).
pub fn repr_python(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        Value::Number(n) => match (n.as_i64(), n.as_u64(), n.as_f64()) {
            (Some(i), _, _) => i.to_string(),
            (_, Some(u), _) => u.to_string(),
            (_, _, Some(f)) if f.fract() == 0.0 && f.abs() < 1e16 => format!("{f:.1}"),
            (_, _, Some(f)) => f.to_string(),
            _ => n.to_string(),
        },
        Value::String(s) => repr_texte(s),
        Value::Array(a) => format!("[{}]", a.iter().map(repr_python).collect::<Vec<_>>().join(", ")),
        Value::Object(o) => format!(
            "{{{}}}",
            o.iter().map(|(k, v)| format!("{}: {}", repr_texte(k), repr_python(v))).collect::<Vec<_>>().join(", ")
        ),
    }
}

fn repr_texte(s: &str) -> String {
    let guillemet = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut out = String::from(guillemet);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == guillemet => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7F => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push(guillemet);
    out
}

fn entier(v: &Value) -> Option<i64> {
    // bool n'est pas un entier ; 12.0 non plus (comme `_entier`)
    v.as_i64()
}

fn valider_composition(brut: Option<&Value>, erreurs: &mut Vec<Message>) -> Composition {
    let mut compo = Composition::default();
    let objet = match brut {
        None => return compo,
        Some(Value::Object(o)) => o,
        Some(_) => {
            erreurs.push(msg!("reglages.composition_invalide"));
            return compo;
        }
    };
    for c in champs() {
        let Some(v) = objet.get(&c.cle) else { continue };
        let valide = match v {
            Value::Null => Some(None),
            _ => entier(v)
                .filter(|&p| p == POSITION_ABSENTE as i64 || (0..c.positions as i64).contains(&p))
                .map(|p| Some(p as i32)),
        };
        match valide {
            Some(p) => compo.definir(&c.cle, p),
            None => erreurs.push(msg!("reglages.position_invalide", module = c.nom(), valeur = repr_python(v))),
        }
    }
    compo
}

/// Réglages lus -> (réglages complets, erreurs).
pub fn valider_reglages(brut: &Value) -> (Reglages, Vec<Message>) {
    let mut r = Reglages::default();
    let mut erreurs = Vec::new();
    let Value::Object(o) = brut else {
        return (r, vec![msg!("reglages.contenu_inattendu")]);
    };
    let mut invalide = |cle: &str, v: &Value, defaut: Value| {
        erreurs.push(msg!("reglages.cle_invalide", cle = cle, valeur = repr_python(v), defaut = repr_python(&defaut)));
    };
    if let Some(v) = o.get("port") {
        match v.as_str() {
            Some(s) => r.port = s.to_owned(),
            None => invalide("port", v, Value::from(r.port.clone())),
        }
    }
    if let Some(v) = o.get("liaison") {
        match v.as_str().filter(|s| LIAISONS.contains(s)) {
            Some(s) => r.liaison = s.to_owned(),
            None => invalide("liaison", v, Value::from(r.liaison.clone())),
        }
    }
    if let Some(v) = o.get("adresse") {
        match entier(v).and_then(|a| u8::try_from(a).ok()) {
            Some(a) => r.adresse = a,
            None => invalide("adresse", v, Value::from(r.adresse)),
        }
    }
    if let Some(v) = o.get("delai_verif") {
        match entier(v).filter(|d| (DELAI_VERIF_MIN as i64..=DELAI_VERIF_MAX as i64).contains(d)) {
            Some(d) => r.delai_verif = d as u32,
            None => invalide("delai_verif", v, Value::from(r.delai_verif)),
        }
    }
    if let Some(v) = o.get("maintenir") {
        match v.as_bool() {
            Some(b) => r.maintenir = b,
            None => invalide("maintenir", v, Value::from(r.maintenir)),
        }
    }
    if let Some(v) = o.get("theme") {
        match v.as_str().filter(|s| THEMES.contains(s)) {
            Some(s) => r.theme = s.to_owned(),
            None => invalide("theme", v, Value::from(r.theme.clone())),
        }
    }
    if let Some(v) = o.get("journal_ouvert") {
        match v.as_bool() {
            Some(b) => r.journal_ouvert = b,
            None => invalide("journal_ouvert", v, Value::from(r.journal_ouvert)),
        }
    }
    r.composition = valider_composition(o.get("composition"), &mut erreurs);
    (r, erreurs)
}

/// `%APPDATA%\FlapFlap\reglages.json` sous Windows, `~/.config/flapflap/`
/// ailleurs ; `env` : lecture d'une variable d'environnement.
pub fn chemin_reglages(windows: bool, env: impl Fn(&str) -> Option<String>) -> PathBuf {
    match env("APPDATA").filter(|a| windows && !a.is_empty()) {
        Some(a) => Path::new(&a).join("FlapFlap").join("reglages.json"),
        None => {
            let maison = env("HOME").or_else(|| env("USERPROFILE")).unwrap_or_default();
            Path::new(&maison).join(".config").join("flapflap").join("reglages.json")
        }
    }
}

/// Lit le fichier ; absent -> défauts sans erreur ; illisible ou corrompu ->
/// défauts et une erreur. Un BOM UTF-8 éventuel est toléré.
pub fn charger_reglages(chemin: &Path) -> (Reglages, Vec<Message>) {
    let octets = match fs::read(chemin) {
        Ok(o) => o,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return (Reglages::default(), Vec::new()),
        Err(e) => return (Reglages::default(), vec![msg!("reglages.illisible", erreur = e.to_string())]),
    };
    let octets = octets.strip_prefix(b"\xEF\xBB\xBF".as_slice()).unwrap_or(&octets);
    let brut = std::str::from_utf8(octets)
        .map_err(|e| e.to_string())
        .and_then(|t| serde_json::from_str::<Value>(t).map_err(|e| e.to_string()));
    match brut {
        Ok(v) => valider_reglages(&v),
        Err(e) => (Reglages::default(), vec![msg!("reglages.illisible", erreur = e)]),
    }
}

/// Écriture atomique : fichier temporaire dans le même dossier, synchronisé
/// sur le disque, puis renommé ; une coupure laisse l'ancien fichier ou le
/// nouveau, entier.
pub fn ecrire_reglages(chemin: &Path, r: &Reglages) -> io::Result<()> {
    ecrire_atomique(chemin, r, |tmp, dest| fs::rename(tmp, dest))
}

/// `renommer` remplacé dans les tests (panne simulée).
pub fn ecrire_atomique(
    chemin: &Path,
    r: &Reglages,
    renommer: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    static COMPTEUR: AtomicU32 = AtomicU32::new(0);
    let dossier = chemin.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dossier)?;
    let n = COMPTEUR.fetch_add(1, Ordering::Relaxed);
    let tmp = dossier.join(format!(".reglages-{}-{n}.tmp", std::process::id()));
    let resultat = (|| {
        let mut f = fs::File::create(&tmp)?;
        let texte = serde_json::to_string_pretty(r).map_err(io::Error::other)?;
        f.write_all(texte.as_bytes())?;
        f.sync_all()?;
        drop(f);
        renommer(&tmp, chemin)
    })();
    if resultat.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    resultat
}

/// Composition -> positions des 8 modules (neutre pour None).
pub fn positions(compo: &Composition) -> Vec<i32> {
    champs().iter().map(|c| compo.get(&c.cle).unwrap_or_else(|| c.neutre())).collect()
}

/// Positions des 8 modules -> composition (None pour le neutre).
pub fn composition(positions: &[i32]) -> Composition {
    Composition(
        champs()
            .iter()
            .zip(positions)
            .map(|(c, &p)| (c.cle.clone(), (p != c.neutre()).then_some(p)))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tables::tables;

    #[test]
    fn constantes_egales_au_json() {
        let k = &tables().constantes;
        assert_eq!(k.version_reglages, VERSION_REGLAGES);
        assert_eq!(k.delai_verif_s, DELAI_VERIF);
        assert_eq!(k.delai_verif_min_s, DELAI_VERIF_MIN);
        assert_eq!(k.delai_verif_max_s, DELAI_VERIF_MAX);
        assert_eq!(k.delai_sauvegarde_ms, DELAI_SAUVEGARDE_MS);
        let t = &tables().textes;
        assert_eq!([t.liaisons.envoi_seul.is_empty(), t.liaisons.relecture.is_empty()], [false, false]);
        let mut themes: Vec<&str> = t.themes.values().map(String::as_str).collect();
        themes.sort();
        assert_eq!(themes, ["dark", "light", "system"]);
    }

    #[test]
    fn repr_comme_python() {
        use serde_json::json;
        assert_eq!(repr_python(&json!(null)), "None");
        assert_eq!(repr_python(&json!(true)), "True");
        assert_eq!(repr_python(&json!(12.0)), "12.0");
        assert_eq!(repr_python(&json!(1.5)), "1.5");
        assert_eq!(repr_python(&json!("RS485")), "'RS485'");
        assert_eq!(repr_python(&json!("l'eau")), "\"l'eau\"");
        assert_eq!(repr_python(&json!([13, "a"])), "[13, 'a']");
    }
}
