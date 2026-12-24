//! Messages du Rust (décision C8) : chaque `msg!("clé", nom = …)` des sources
//! du cœur et de l'application Tauri existe dans app/i18n/fr.json et nomme
//! exactement les paramètres de son gabarit ; aucun message n'est construit
//! autrement. Les branches qu'aucun scénario n'atteint sont ainsi vérifiées
//! aussi (Display rendrait la clé, ou « {nom} », sans échouer).

use flapflap_core::cotapi::signification_r4;
use flapflap_core::message::noms_parametres;
use flapflap_core::service::Cible;
use flapflap_core::tables::{champs, tables};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn fr() -> serde_json::Map<String, Value> {
    serde_json::from_str(include_str!("../../../i18n/fr.json")).expect("fr.json")
}

/// Sources Rust (cœur et application), commentaires retirés : les exemples
/// de la documentation ne sont pas des appels.
fn sources() -> Vec<(PathBuf, String)> {
    fn parcourir(d: &Path, out: &mut Vec<(PathBuf, String)>) {
        for e in std::fs::read_dir(d).unwrap_or_else(|e| panic!("{} : {e}", d.display())) {
            let p = e.unwrap().path();
            if p.is_dir() {
                parcourir(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let texte = std::fs::read_to_string(&p).unwrap();
                let code: Vec<&str> =
                    texte.lines().map(|l| if l.trim_start().starts_with("//") { "" } else { l }).collect();
                out.push((p, code.join("\n")));
            }
        }
    }
    let racine = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut fichiers = Vec::new();
    parcourir(&racine.join("src"), &mut fichiers);
    parcourir(&racine.join("../../src-tauri/src"), &mut fichiers);
    fichiers
}

/// Indice qui suit la parenthèse fermant celle de `debut` (chaînes et
/// caractères littéraux sautés).
fn fin_groupe(s: &[u8], debut: usize) -> usize {
    let mut profondeur = 0;
    let mut i = debut;
    while i < s.len() {
        match s[i] {
            b'"' => {
                i += 1;
                while s[i] != b'"' {
                    if s[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
            }
            b'\'' if i + 2 < s.len() && s[i + 2] == b'\'' => i += 2,
            b'(' | b'[' | b'{' => profondeur += 1,
            b')' | b']' | b'}' => {
                profondeur -= 1;
                if profondeur == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    panic!("parenthèse non fermée");
}

/// Arguments de premier niveau d'un appel (séparés par des virgules).
fn arguments(interieur: &str) -> Vec<String> {
    let s = interieur.as_bytes();
    let mut args = Vec::new();
    let (mut debut, mut i) = (0, 0);
    while i < s.len() {
        match s[i] {
            b'"' | b'(' | b'[' | b'{' => {
                let fin = if s[i] == b'"' {
                    let mut j = i + 1;
                    while s[j] != b'"' {
                        if s[j] == b'\\' {
                            j += 1;
                        }
                        j += 1;
                    }
                    j + 1
                } else {
                    // groupe de même nature : la recherche de fin compte tous les types
                    fin_groupe(s, i)
                };
                i = fin;
                continue;
            }
            b',' => {
                args.push(interieur[debut..i].trim().to_owned());
                debut = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    let dernier = interieur[debut..].trim();
    if !dernier.is_empty() {
        args.push(dernier.to_owned());
    }
    args
}

struct Appel {
    lieu: String,
    cle: String,
    params: BTreeSet<String>,
}

fn appels() -> Vec<Appel> {
    let mut out = Vec::new();
    for (p, code) in sources() {
        let octets = code.as_bytes();
        let mut depart = 0;
        while let Some(k) = code[depart..].find("msg!(").map(|k| k + depart) {
            let ouvrante = k + "msg!".len();
            let fin = fin_groupe(octets, ouvrante);
            let args = arguments(&code[ouvrante + 1..fin - 1]);
            let ligne = code[..k].lines().count();
            let lieu = format!("{}:{ligne}", p.file_name().unwrap().to_string_lossy());
            let cle = args.first().and_then(|a| a.strip_prefix('"')).and_then(|a| a.strip_suffix('"'));
            let Some(cle) = cle else { panic!("{lieu} : msg! sans clé littérale") };
            let params = args[1..]
                .iter()
                .map(|a| {
                    let (nom, _) = a.split_once('=').unwrap_or_else(|| panic!("{lieu} : argument « {a} » sans nom"));
                    nom.trim().to_owned()
                })
                .collect();
            out.push(Appel { lieu, cle: cle.to_owned(), params });
            depart = fin;
        }
    }
    out
}

#[test]
fn chaque_message_a_sa_cle_et_les_parametres_du_gabarit() {
    let fr = fr();
    let appels = appels();
    // garde-fou du lecteur lui-même : il voit bien les appels
    assert!(appels.len() > 250, "{} appels msg! seulement", appels.len());
    let mut erreurs = Vec::new();
    for a in &appels {
        let attendus: BTreeSet<String> = match fr.get(&a.cle) {
            Some(Value::String(g)) => noms_parametres(g).into_iter().collect(),
            Some(Value::Object(formes)) => {
                let mut n: BTreeSet<String> = formes.values().filter_map(Value::as_str).flat_map(noms_parametres).collect();
                n.insert("n".into());
                n
            }
            _ => {
                erreurs.push(format!("{} : clé absente de fr.json : {}", a.lieu, a.cle));
                continue;
            }
        };
        if attendus != a.params {
            erreurs.push(format!("{} : {} : paramètres {:?}, gabarit {:?}", a.lieu, a.cle, a.params, attendus));
        }
    }
    assert!(erreurs.is_empty(), "\n{}", erreurs.join("\n"));
}

#[test]
fn aucun_message_construit_sans_la_macro() {
    for (p, code) in sources() {
        if p.ends_with("message.rs") {
            continue;
        }
        assert!(!code.contains("Message::new("), "{} : Message::new hors de message.rs (utiliser msg!)", p.display());
    }
}

#[test]
fn separateurs_de_liste() {
    let fr = fr();
    for cle in [flapflap_core::message::VIRGULE, flapflap_core::message::POINT_VIRGULE] {
        assert!(fr.contains_key(cle), "{cle}");
    }
}

/// Langues (lot 3) : chaque dictionnaire a exactement les clés du français,
/// les mêmes paramètres, les catégories de pluriel de sa langue, et garde ce
/// dont l'interface a besoin : espaces de tête (lignes de détail, hors barre
/// d'état), flèches -> et <- (couleur des trames), points de suspension
/// finaux (« Terminé » à la fin d'une opération).
#[test]
fn dictionnaires_complets_et_coherents() {
    use flapflap_core::message::{dictionnaire, LANGUES};
    let pluriels = |l: &str| -> BTreeSet<&str> {
        match l {
            "fr" | "it" => ["one", "many", "other"].into(),
            _ => ["one", "other"].into(),
        }
    };
    let formes = |v: &Value| -> Vec<String> {
        match v {
            Value::String(s) => vec![s.clone()],
            Value::Object(o) => o.values().filter_map(Value::as_str).map(str::to_owned).collect(),
            _ => vec![],
        }
    };
    let fr = dictionnaire("fr");
    let mut erreurs = Vec::new();
    for l in LANGUES {
        let d = dictionnaire(l);
        let cles: BTreeSet<&String> = d.keys().collect();
        let attendues: BTreeSet<&String> = fr.keys().collect();
        if cles != attendues {
            erreurs.push(format!("{l} : clés {:?} / {:?}", cles.difference(&attendues).collect::<Vec<_>>(), attendues.difference(&cles).collect::<Vec<_>>()));
            continue;
        }
        for (k, v) in d {
            let r = &fr[k];
            if let Value::Object(o) = v {
                let c: BTreeSet<&str> = o.keys().map(String::as_str).collect();
                if c != pluriels(l) {
                    erreurs.push(format!("{l} : {k} : catégories {c:?}"));
                }
            }
            let p = |x: &Value| formes(x).iter().flat_map(|f| noms_parametres(f)).collect::<BTreeSet<_>>();
            if p(v) != p(r) {
                erreurs.push(format!("{l} : {k} : paramètres {:?} au lieu de {:?}", p(v), p(r)));
            }
            let r0 = formes(r).first().cloned().unwrap_or_default();
            for f in formes(v) {
                let tete = |s: &str| s.len() - s.trim_start().len();
                if !k.starts_with("liste.") && tete(&f) != tete(&r0) {
                    erreurs.push(format!("{l} : {k} : espaces de tête"));
                }
                for fleche in ["->", "<-"] {
                    if f.trim_start().starts_with(fleche) != r0.trim_start().starts_with(fleche) {
                        erreurs.push(format!("{l} : {k} : flèche {fleche}"));
                    }
                }
                let suspension = |s: &str| s.ends_with("...") || s.ends_with('…');
                if suspension(&f) != suspension(&r0) {
                    erreurs.push(format!("{l} : {k} : points de suspension"));
                }
            }
        }
    }
    assert!(erreurs.is_empty(), "\n{}", erreurs.join("\n"));
}

#[test]
fn langue_du_systeme_et_titre() {
    use flapflap_core::message::{langue_preferee, resoudre_langue};
    let v = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(langue_preferee(&v(&["de-CH", "fr-CH"])), "de");
    assert_eq!(langue_preferee(&v(&["es-ES", "it-IT"])), "it");
    assert_eq!(langue_preferee(&v(&["es-ES"])), "en");
    assert_eq!(langue_preferee(&[]), "en");
    assert_eq!(resoudre_langue("systeme", &v(&["fr-FR"])), "fr");
    assert_eq!(resoudre_langue("it", &v(&["fr-FR"])), "it");
    assert_eq!(resoudre_langue("pseudo", &v(&["de-DE"])), "fr");
    let titre = flapflap_core::msg!("fenetre.titre");
    assert_eq!(titre.rendre("de"), "FLAPFLAP — Siders, Gleis 3");
    assert!(["fr", "de", "it", "en"].iter().all(|l| titre.rendre(l).starts_with("FLAPFLAP")), "le script des captures cherche la fenêtre par « FLAPFLAP »");
}

/// Textes venus des tables Python (une seule source pour Python) et repris
/// dans fr.json pour l'application : égaux en français.
#[test]
fn noms_des_modules_egaux_aux_libelles() {
    for c in champs() {
        assert_eq!(c.nom().to_string(), c.libelle, "{}", c.cle);
    }
    let t = tables();
    assert_eq!(Cible::Tableau.libelle().to_string(), t.textes.cibles.tableau);
    assert_eq!(Cible::Modules.libelle().to_string(), t.textes.cibles.modules);
    for (c, texte) in &t.r4_signif {
        assert_eq!(signification_r4(*c).to_string(), *texte, "R4 « {c} »");
    }
    assert_eq!(signification_r4('Z').to_string(), "?Z");
}
