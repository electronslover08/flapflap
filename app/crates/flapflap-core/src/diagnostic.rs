//! Rapport de diagnostic (« Exporter un diagnostic… », lot 5) : versions,
//! réglages, préférences, fin du journal, rapport de plantage, pour joindre à
//! un signalement. Aucune donnée personnelle : le dossier de l'utilisateur est
//! remplacé par `%USERPROFILE%` dans le texte **final** (chemins du journal
//! compris, sous toutes leurs formes : `\`, `/`, `\\` des chaînes JSON,
//! majuscules ou non) ; les noms des jeux de couleurs personnalisés (texte
//! libre) sont remplacés par leur nombre. Le nom d'utilisateur seul n'est
//! jamais cherché ailleurs que dans ce chemin (il peut être un mot courant).

use serde_json::Value;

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
