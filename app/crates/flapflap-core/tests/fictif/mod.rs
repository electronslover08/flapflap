//! Tableaux inventés pour les tests : gares, textes et numéros de palettes
//! n'existent sur aucun vrai tableau.

#![allow(dead_code)]

use flapflap_core::panneau::Panneau;
use serde_json::{json, Map, Value};
use std::sync::Arc;

fn palette(texte: &str) -> Value {
    json!({ "texte": texte, "fond": "#2d327d", "couleur_texte": "#ffffff", "italique": false, "oeil": false, "zone_gauche": null, "cartouche": null })
}

struct M {
    cle: &'static str,
    fonction: &'static str,
    numero: u8,
    ligne: u8,
    x: u32,
    largeur: u32,
    positions: usize,
    textes: Vec<(usize, String)>,
    obsoletes: Vec<usize>,
}

fn m(cle: &'static str, fonction: &'static str, numero: u8, place: (u8, u32, u32), positions: usize, textes: &[(usize, &str)], obsoletes: &[usize]) -> M {
    let textes = textes.iter().map(|(p, t)| (*p, (*t).to_owned())).collect();
    M { cle, fonction, numero, ligne: place.0, x: place.1, largeur: place.2, positions, textes, obsoletes: obsoletes.to_vec() }
}

fn heures() -> Vec<M> {
    let mut h = m("heure", "heure", 1, (0, 0, 150), 40, &[], &[]);
    h.textes = (0..24).map(|n| (n, format!("{n}."))).collect();
    let mut min = m("minute", "minute", 1, (0, 162, 150), 62, &[], &[]);
    min.textes = (0..60).map(|n| (n, format!("{n:02}"))).collect();
    vec![h, min]
}

fn json(id: &str, gare: &str, type_panneau: &str, ordre_prouve: bool, modules: Vec<M>, bini: Value) -> Value {
    let r4: String = modules.iter().map(|m| if m.positions == 40 { '4' } else { '6' }).collect();
    let modules: Vec<Value> = modules
        .into_iter()
        .enumerate()
        .map(|(rang, m)| {
            let palettes: Map<String, Value> = m.textes.iter().map(|(p, t)| (p.to_string(), palette(t))).collect();
            json!({
                "cle": m.cle, "fonction": m.fonction, "numero": m.numero, "libelle": null,
                "ligne": m.ligne, "x_mm": m.x, "largeur_mm": m.largeur,
                "positions": m.positions, "table": m.positions.to_string(), "rang": rang, "neutre": m.positions - 1,
                "palettes": palettes, "obsoletes": m.obsoletes,
            })
        })
        .collect();
    json!({
        "schema": 1, "id": id, "gare": gare, "id_api": 8599999, "type": type_panneau, "voies": ["1", "2"],
        "variante": null, "etat": "non_controle", "ordre_prouve": ordre_prouve, "r4_attendu": r4,
        "modules": modules, "bini": bini, "source": { "document": "inventé", "pages": {} },
    })
}

/// 7 modules, P5(3), ordre prouvé (déclaré par le fichier).
pub fn valbourg() -> Value {
    let mut modules = heures();
    modules.extend([
        m("categorie", "categorie", 1, (0, 751, 738), 62, &[(4, "RZ"), (5, "Navette bleue")], &[5]),
        m("via1", "via", 1, (1, 0, 738), 62, &[(12, "Montclair"), (13, "Rochebrune")], &[]),
        m("remarque", "remarque", 1, (1, 751, 738), 62, &[(7, "voitures en tête")], &[]),
        m("via2", "via", 2, (2, 0, 738), 62, &[(20, "Accès interdit"), (21, "Montclair")], &[21]),
        // le même texte sur une palette périmée (3) et une valable (30)
        m("destination", "destination", 1, (2, 751, 738), 62, &[(3, "Hautepierre"), (30, "Hautepierre"), (31, "merci"), (32, "Vieux-Moulin")], &[3, 32]),
    ]);
    json("valbourg-1", "Valbourg", "P5(3)", true, modules, json!([{ "module": "via2", "position": 20 }, { "module": "destination", "position": 31 }]))
}

/// 6 modules, P3v(2), ordre non prouvé.
pub fn hautepierre() -> Value {
    let mut modules = heures();
    modules.extend([
        m("retard", "retard", 1, (0, 388, 350), 40, &[(1, "env. 5 min plus tard")], &[]),
        m("categorie", "categorie", 1, (0, 751, 738), 62, &[(9, "RZ")], &[]),
        m("via", "via", 1, (1, 0, 738), 62, &[(2, "Valbourg")], &[]),
        m("destination", "destination", 1, (1, 751, 738), 62, &[(44, "Montclair")], &[]),
    ]);
    json("hautepierre-ouest", "Hautepierre", "P3v(2)", false, modules, json!([]))
}

pub fn lire(v: &Value) -> Arc<Panneau> {
    Arc::new(Panneau::lire(v).unwrap_or_else(|e| panic!("{}", e.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n"))))
}
