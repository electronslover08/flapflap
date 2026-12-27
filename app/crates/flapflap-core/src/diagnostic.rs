//! Rapport de diagnostic (« Exporter un diagnostic… », lot 5) : versions,
//! réglages, préférences, fin du journal, rapport de plantage, pour joindre à
//! un signalement. Aucune donnée personnelle : le dossier de l'utilisateur est
//! remplacé par `%USERPROFILE%` dans le texte **final** (chemins du journal
//! compris, sous toutes leurs formes : `\`, `/`, `\\` des chaînes JSON,
//! majuscules ou non) ; les noms des jeux de couleurs personnalisés (texte
//! libre) et les compositions des autres tableaux sont remplacés par leur
//! nombre, et les textes de palettes importés n'y sont pas (`masquer_textes`).
//! Le nom d'utilisateur seul n'est
//! jamais cherché ailleurs que dans ce chemin (il peut être un mot courant).

use crate::message::Message;
use crate::msg;
use crate::panneau::Panneau;
use serde_json::Value;
use std::collections::BTreeSet;
use std::sync::Arc;

pub struct Diagnostic<'a> {
    pub version: &'a str,
    pub build: &'a str,
    pub windows: &'a str,
    pub webview: &'a str,
    pub langue: &'a str,
    pub simulateur: bool,
    pub reglages: &'a Value,
    pub preferences: &'a Value,
    /// Lignes du journal, les plus récentes en dernier.
    pub journal: &'a [String],
    pub crash: Option<&'a str>,
    /// Dossier de l'utilisateur (variable USERPROFILE), remplacé partout.
    pub profil: Option<&'a str>,
}

/// Lignes du journal gardées au plus.
pub const LIGNES_JOURNAL: usize = 500;

pub fn rapport(d: &Diagnostic) -> String {
    let mut prefs = d.preferences.clone();
    if let Some(a) = prefs.get_mut("apparence").and_then(Value::as_object_mut) {
        let n = a.get("jeux_perso").and_then(Value::as_array).map_or(0, Vec::len);
        a.insert("jeux_perso".into(), Value::String(format!("{n} jeu(x) personnalisé(s), noms omis")));
    }
    if let Some(p) = prefs.get_mut("panneau").and_then(Value::as_object_mut) {
        let n = p.get("compositions").and_then(Value::as_object).map_or(0, |c| c.len());
        p.insert("compositions".into(), Value::String(format!("{n} composition(s) d'autres tableaux, omises")));
        let n = p.get("obsoletes_perso").and_then(Value::as_object).map_or(0, |c| c.len());
        p.insert("obsoletes_perso".into(), Value::String(format!("{n} tableau(x) aux palettes changées à la main, positions omises")));
    }
    let joli = |v: &Value| serde_json::to_string_pretty(v).unwrap_or_default();
    let debut = d.journal.len().saturating_sub(LIGNES_JOURNAL);
    let mut t = String::new();
    t.push_str("FLAPFLAP - rapport de diagnostic\r\n");
    t.push_str(&format!("Version : {}\r\nBuild : {}\r\nWindows : {}\r\nWebView2 : {}\r\nLangue : {}\r\nSimulateur : {}\r\n", d.version, d.build, d.windows, d.webview, d.langue, if d.simulateur { "oui" } else { "non" }));
    t.push_str("\r\n## reglages.json\r\n");
    t.push_str(&joli(d.reglages));
    t.push_str("\r\n\r\n## preferences.json\r\n");
    t.push_str(&joli(&prefs));
    t.push_str(&format!("\r\n\r\n## Journal ({} dernières lignes sur {})\r\n", d.journal.len() - debut, d.journal.len()));
    for l in &d.journal[debut..] {
        t.push_str(l);
        t.push_str("\r\n");
    }
    t.push_str("\r\n## crash.txt\r\n");
    t.push_str(d.crash.unwrap_or("(aucun plantage enregistré)"));
    t.push_str("\r\n");
    match d.profil {
        Some(p) => anonymiser(&t, p),
        None => t,
    }
}

/// Textes des palettes des tableaux importés, sauf ceux qui existent aussi à
/// Sierre (publics). Les plus longs d'abord : « Valbourg Ville » avant
/// « Valbourg ». Les nombres (heure, minute, retard) ne disent rien d'une gare.
pub fn textes_prives(importes: &[Arc<Panneau>]) -> Vec<String> {
    fn textes(p: &Panneau) -> impl Iterator<Item = &str> {
        // le texte complet (zone gauche comprise) et le texte seul
        p.modules.iter().flat_map(|m| m.palettes.values().map(|x| x.texte.trim()).chain(m.textes.values().map(String::as_str)))
    }
    let publics: BTreeSet<&str> = textes(Panneau::sierre()).collect();
    let prives: BTreeSet<&str> = importes
        .iter()
        .flat_map(|p| textes(p))
        .filter(|t| t.chars().any(char::is_alphabetic) && !publics.contains(t))
        .collect();
    let mut prives: Vec<String> = prives.into_iter().map(str::to_owned).collect();
    prives.sort_by_key(|t| std::cmp::Reverse(t.len()));
    prives
}

/// Remplace, dans chaque ligne du journal, un texte privé entouré d'autre chose
/// que des lettres et des chiffres (« Au » ne coupe pas « Aucun »).
pub fn masquer_textes(journal: &[String], prives: &[String]) -> Vec<String> {
    let masque: Message = msg!("diagnostic.texte_masque");
    let masque = masque.to_string();
    journal.iter().map(|l| prives.iter().fold(l.clone(), |l, t| masquer(&l, t, &masque))).collect()
}

fn masquer(ligne: &str, texte: &str, masque: &str) -> String {
    let mut sortie = String::with_capacity(ligne.len());
    let mut reste = ligne;
    while let Some(i) = reste.find(texte) {
        let (avant, suite) = (&reste[..i], &reste[i + texte.len()..]);
        let bord = |c: Option<char>| !c.is_some_and(char::is_alphanumeric);
        let precedent = avant.chars().next_back().or(sortie.chars().next_back());
        sortie.push_str(avant);
        if bord(precedent) && bord(suite.chars().next()) {
            sortie.push_str(masque);
        } else {
            sortie.push_str(texte);
        }
        reste = suite;
    }
    sortie.push_str(reste);
    sortie
}

/// Remplace le dossier de l'utilisateur par `%USERPROFILE%`, sous ses formes
/// `C:\Users\x`, `C:/Users/x` et `C:\\Users\\x` (JSON), sans tenir compte des
/// majuscules (ASCII, comme les chemins Windows).
pub fn anonymiser(texte: &str, profil: &str) -> String {
    let profil = profil.trim_end_matches(['\\', '/']);
    if profil.len() < 4 {
        return texte.to_owned();
    }
    let mut sortie = texte.to_owned();
    for forme in [profil.replace('/', "\\").replace('\\', "\\\\"), profil.replace('/', "\\"), profil.replace('\\', "/")] {
        sortie = remplacer_sans_casse(&sortie, &forme, "%USERPROFILE%");
    }
    sortie
}

fn remplacer_sans_casse(texte: &str, motif: &str, par: &str) -> String {
    let (t, m) = (texte.as_bytes(), motif.as_bytes());
    let mut sortie = String::with_capacity(texte.len());
    let (mut i, mut copie) = (0, 0);
    while i + m.len() <= t.len() {
        if texte.is_char_boundary(i) && texte.is_char_boundary(i + m.len()) && t[i..i + m.len()].eq_ignore_ascii_case(m) {
            sortie.push_str(&texte[copie..i]);
            sortie.push_str(par);
            i += m.len();
            copie = i;
        } else {
            i += 1;
        }
    }
    sortie.push_str(&texte[copie..]);
    sortie
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn aucune_donnee_personnelle() {
        let profil = r"C:\Users\Jean Dupont";
        let reglages = json!({ "port": "COM3", "adresse": 20 });
        let prefs = json!({ "apparence": { "jeux_perso": [{ "nom": "Bleu de Jean Dupont" }, { "nom": "x" }] }, "chemin": r"C:\Users\Jean Dupont\AppData" });
        let journal: Vec<String> = vec![
            r"10:00:00  Protocole ajouté à c:\users\jean dupont\AppData\Roaming\FlapFlap\Palinc.log.".into(),
            "10:00:01  C:/Users/JEAN DUPONT/Documents".into(),
            "10:00:02  Jean Dupont n'est pas un chemin".into(),
        ];
        let r = rapport(&Diagnostic {
            version: "0.2.0",
            build: "abc1234",
            windows: "build 26300",
            webview: "142.0",
            langue: "fr",
            simulateur: false,
            reglages: &reglages,
            preferences: &prefs,
            journal: &journal,
            crash: Some(r"panique dans C:\Users\Jean Dupont\x.rs"),
            profil: Some(profil),
        });
        let bas = r.to_lowercase();
        // le nom ne reste que là où il n'est pas un chemin (ligne 3, texte libre du journal)
        assert_eq!(bas.matches("jean dupont").count(), 1, "{r}");
        assert!(!bas.contains(r"users\jean") && !bas.contains("users/jean") && !bas.contains(r"users\\jean"), "{r}");
        assert_eq!(r.matches("%USERPROFILE%").count(), 4, "{r}");
        assert!(r.contains("2 jeu(x) personnalisé(s), noms omis") && !r.contains("Bleu de"));
        assert!(r.contains("COM3"));
    }

    /// Tableaux importés : ni leurs textes, ni leurs compositions dans le
    /// rapport ; ceux de Sierre, publics, restent.
    #[test]
    fn aucun_texte_d_un_tableau_importe() {
        let palette = |t: &str| json!({ "texte": t, "fond": "#2d327d", "couleur_texte": "#ffffff", "italique": false, "oeil": false, "zone_gauche": null, "cartouche": null });
        let module = json!({
            "cle": "destination", "fonction": "destination", "numero": 1, "libelle": null, "ligne": 0, "x_mm": 0, "largeur_mm": 738,
            "positions": 62, "table": "62", "rang": 0, "neutre": 61, "obsoletes": [],
            "palettes": { "1": palette("Hautepierre"), "2": palette("Hautepierre-les-Bains"), "3": palette("Brig"), "4": palette("7") },
        });
        let p = Panneau::lire(&json!({
            "schema": 1, "id": "valbourg-1", "gare": "Valbourg", "type": "P5(3)", "voies": null, "etat": "non_controle",
            "ordre_prouve": false, "bini": [], "modules": [module],
        }))
        .unwrap();
        let prives = textes_prives(&[Arc::new(p)]);
        let journal: Vec<String> = [
            "Destination : Hautepierre-les-Bains (position 2)",
            "Relu : Hautepierre, 7",
            "Destination : Brig",
            "Port COM7 ouvert",
        ]
        .map(String::from)
        .into();
        let journal = masquer_textes(&journal, &prives);
        let prefs = json!({ "panneau": { "compositions": { "valbourg-1": { "destination": 2 } }, "obsoletes_perso": { "valbourg-1": { "destination": { "3": true } } } } });
        let r = rapport(&Diagnostic { version: "", build: "", windows: "", webview: "", langue: "fr", simulateur: false, reglages: &json!({}), preferences: &prefs, journal: &journal, crash: None, profil: None });
        assert!(!r.to_lowercase().contains("hautepierre") && !r.contains("les-Bains"), "{r}");
        assert_eq!(r.matches("[texte masqué]").count(), 2, "{r}");
        assert!(r.contains("Relu : [texte masqué], 7"), "un nombre ne dit rien d'une gare : {r}");
        assert!(r.contains("Destination : Brig") && r.contains("Port COM7 ouvert"), "{r}");
        assert!(r.contains("1 composition(s) d'autres tableaux, omises") && !r.contains("\"destination\""), "{r}");
        assert!(r.contains("1 tableau(x) aux palettes changées à la main"), "{r}");
    }

    #[test]
    fn journal_limite_aux_dernieres_lignes() {
        let journal: Vec<String> = (0..600).map(|i| format!("ligne {i}")).collect();
        let v = json!({});
        let r = rapport(&Diagnostic { version: "", build: "", windows: "", webview: "", langue: "fr", simulateur: true, reglages: &v, preferences: &v, journal: &journal, crash: None, profil: None });
        assert!(r.contains("ligne 599") && r.contains("ligne 100") && !r.contains("ligne 99\r\n"));
        assert!(r.contains("500 dernières lignes sur 600"));
    }

    #[test]
    fn remplacement_respecte_les_caracteres() {
        assert_eq!(anonymiser(r"é C:\USERS\Zoé\a", r"C:\Users\Zoé"), r"é %USERPROFILE%\a");
        assert_eq!(anonymiser("x", "C:"), "x");
    }
}
