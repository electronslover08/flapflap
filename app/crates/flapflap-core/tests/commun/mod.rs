//! Outils partagés des tests d'intégration : valeurs de contrôle produites
//! par outils/generer_cas_tests.py (app/donnees-test/cas_python.json).

#![allow(dead_code)]

use serde_json::Value;
use std::sync::OnceLock;

pub fn cas() -> &'static Value {
    static CAS: OnceLock<Value> = OnceLock::new();
    CAS.get_or_init(|| {
        let chemin = concat!(env!("CARGO_MANIFEST_DIR"), "/../../donnees-test/cas_python.json");
        let texte = std::fs::read_to_string(chemin)
            .unwrap_or_else(|e| panic!("{chemin} : {e} (py outils/generer_cas_tests.py)"));
        serde_json::from_str(&texte).expect("cas_python.json illisible")
    })
}

/// Section du fichier, sous forme de liste.
pub fn liste(cle: &str) -> &'static Vec<Value> {
    cas()[cle].as_array().unwrap_or_else(|| panic!("section « {cle} » absente"))
}

pub fn octets(h: &str) -> Vec<u8> {
    (0..h.len()).step_by(2).map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap()).collect()
}

pub fn texte(v: &Value) -> String {
    v.as_str().unwrap_or_else(|| panic!("chaîne attendue : {v}")).to_owned()
}

pub fn chaines(v: &Value) -> Vec<String> {
    v.as_array().unwrap_or_else(|| panic!("liste attendue : {v}")).iter().map(texte).collect()
}

/// Rendu français de référence (`Display`) des messages du cœur : les
/// valeurs de contrôle Python restent des chaînes.
pub fn rendus<T: ToString>(v: impl IntoIterator<Item = T>) -> Vec<String> {
    v.into_iter().map(|m| m.to_string()).collect()
}

pub fn opt_texte(v: &Value) -> Option<String> {
    v.as_str().map(str::to_owned)
}
