//! Réglages : validation comparée à fia_gui.py, fichier identique à celui
//! qu'écrit l'interface Python (partagé), et cas de TestReglages.

mod commun;

use std::path::{Path, PathBuf};

use commun::{chaines, liste, rendus, texte};
use flapflap_core::reglages::*;
use flapflap_core::tables::POSITION_ABSENTE;
use serde_json::{json, Value};

struct Dossier(PathBuf);

impl Dossier {
    fn new(nom: &str) -> Self {
        let d = std::env::temp_dir().join(format!("flapflap-reglages-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        Dossier(d)
    }

    fn fichier(&self) -> PathBuf {
        self.0.join("FlapFlap").join("reglages.json")
    }

    fn ecrire_brut(&self, contenu: &[u8]) {
        std::fs::create_dir_all(self.fichier().parent().unwrap()).unwrap();
        std::fs::write(self.fichier(), contenu).unwrap();
    }

    fn contenu(&self) -> Vec<String> {
        let mut noms: Vec<String> = std::fs::read_dir(self.fichier().parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        noms.sort();
        noms
    }
}

impl Drop for Dossier {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn validation_comme_python() {
    for c in liste("reglages") {
        let (r, erreurs) = valider_reglages(&c["entree"]);
        assert_eq!(serde_json::to_value(&r).unwrap(), c["reglages"], "{}", c["entree"]);
        assert_eq!(rendus(&erreurs), chaines(&c["erreurs"]), "{}", c["entree"]);
    }
}

/// `reglages.json` écrit par la 0.7.0 : relu sans un message, réécrit octet
/// pour octet, sans clé nouvelle.
#[test]
fn fichier_de_la_0_7_0_inchange() {
    let d = Dossier::new("0.7.0");
    let mut n = 0;
    for c in liste("reglages_texte") {
        d.ecrire_brut(texte(&c["texte"]).as_bytes());
        let avant = std::fs::read(d.fichier()).unwrap();
        let lu = charger_reglages(&d.fichier());
        assert!(lu.1.is_empty(), "{:?}", lu.1);
        ecrire_reglages(&d.fichier(), &lu.0).unwrap();
        assert_eq!(std::fs::read(d.fichier()).unwrap(), avant);
        n += 1;
    }
    assert!(n > 0);
}

/// Le fichier écrit est octet pour octet celui de l'interface Python : les
/// deux applications partagent %APPDATA%\FlapFlap\reglages.json.
#[test]
fn meme_fichier_que_python() {
    for c in liste("reglages_texte") {
        let (r, erreurs) = valider_reglages(&c["reglages"]);
        assert!(erreurs.is_empty());
        assert_eq!(serde_json::to_string_pretty(&r).unwrap(), texte(&c["texte"]));
        let d = Dossier::new("texte");
        ecrire_reglages(&d.fichier(), &r).unwrap();
        assert_eq!(std::fs::read_to_string(d.fichier()).unwrap(), texte(&c["texte"]));
    }
}

#[test]
fn emplacement() {
    let env = |nom: &str| match nom {
        "APPDATA" => Some(r"C:\Users\x\AppData\Roaming".to_owned()),
        "HOME" => Some("/home/x".to_owned()),
        _ => None,
    };
    assert_eq!(
        chemin_reglages(true, env),
        Path::new(r"C:\Users\x\AppData\Roaming").join("FlapFlap").join("reglages.json")
    );
    assert_eq!(chemin_reglages(false, env), Path::new("/home/x").join(".config").join("flapflap").join("reglages.json"));
}

#[test]
fn aller_retour() {
    let d = Dossier::new("aller-retour");
    let mut r = Reglages {
        port: "COM5".into(),
        liaison: "relecture".into(),
        adresse: 21,
        delai_verif: 20,
        maintenir: false,
        theme: "dark".into(),
        journal_ouvert: true,
        ..Reglages::default()
    };
    let mut p = positions(&r.composition);
    p[0] = 14;
    p[7] = 26;
    p[4] = POSITION_ABSENTE;
    r.composition = composition(&p);
    ecrire_reglages(&d.fichier(), &r).unwrap();
    assert_eq!(charger_reglages(&d.fichier()), (r.clone(), vec![]));
    // composition en numéros de position, pas en texte ; neutre = null
    let brut: Value = serde_json::from_str(&std::fs::read_to_string(d.fichier()).unwrap()).unwrap();
    assert_eq!(brut["composition"]["destination"], json!(26));
    assert_eq!(brut["composition"]["via1"], json!(-1));
    assert_eq!(brut["composition"]["minute"], Value::Null);
    assert_eq!(positions(&r.composition), p);
}

#[test]
fn fichier_absent() {
    let d = Dossier::new("absent");
    assert_eq!(charger_reglages(&d.fichier()), (Reglages::default(), vec![]));
}

#[test]
fn fichier_corrompu() {
    let d = Dossier::new("corrompu");
    let enorme = "[".repeat(100_000);
    for contenu in ["{pas du json", "", "[1, 2, 3]", "\x00\x01", enorme.as_str()] {
        d.ecrire_brut(contenu.as_bytes());
        let (r, erreurs) = charger_reglages(&d.fichier());
        assert_eq!(r, Reglages::default(), "{:?}", &contenu[..contenu.len().min(20)]);
        assert_eq!(erreurs.len(), 1, "{:?}", &contenu[..contenu.len().min(20)]);
    }
    d.ecrire_brut(b"\xff\xfe\x00 pas de l'UTF-8");
    let (r, erreurs) = charger_reglages(&d.fichier());
    assert_eq!((r, erreurs.len()), (Reglages::default(), 1));
    assert!(erreurs[0].to_string().starts_with("fichier illisible ou corrompu"));
    // BOM UTF-8 (Bloc-notes) toléré
    d.ecrire_brut(b"\xEF\xBB\xBF{\"adresse\": 21}");
    assert_eq!(charger_reglages(&d.fichier()).0.adresse, 21);
}

#[test]
fn valeurs_invalides_ignorees() {
    let d = Dossier::new("invalides");
    let brut = json!({
        "port": "COM7", "liaison": "RS485 : envoi seul", "adresse": 300,
        "delai_verif": 5, "maintenir": "oui", "theme": "violet", "journal_ouvert": true,
        "composition": {"heure": 14, "minute": "32", "destination": 99,
                        "via1": -1, "via2": true, "inconnu": 3}});
    d.ecrire_brut(brut.to_string().as_bytes());
    let (r, erreurs) = charger_reglages(&d.fichier());
    let defaut = Reglages::default();
    assert_eq!(r.port, "COM7"); // valeurs valides gardées
    assert!(r.journal_ouvert);
    assert_eq!(r.composition.get("heure"), Some(14));
    assert_eq!(r.composition.get("via1"), Some(POSITION_ABSENTE));
    assert_eq!(
        (&r.liaison, r.adresse, r.delai_verif, r.maintenir, &r.theme),
        (&defaut.liaison, defaut.adresse, defaut.delai_verif, defaut.maintenir, &defaut.theme)
    );
    for cle in ["minute", "destination", "via2"] {
        assert_eq!(r.composition.get(cle), None, "{cle}");
    }
    assert_eq!(erreurs.len(), 8, "{erreurs:?}");
    let (r, erreurs) = valider_reglages(&json!({"composition": [1, 2]}));
    assert_eq!((r, erreurs.len()), (defaut, 1));
}

#[test]
fn ecriture_atomique() {
    let d = Dossier::new("atomique");
    ecrire_reglages(&d.fichier(), &Reglages::default()).unwrap();
    assert_eq!(d.contenu(), ["reglages.json"]); // pas de .tmp restant
    // échec au renommage : l'ancien fichier reste entier, le temporaire disparaît
    let nouveau = Reglages { adresse: 99, ..Reglages::default() };
    let e = ecrire_atomique(&d.fichier(), &nouveau, |_, _| Err(std::io::Error::other("disque plein (simulé)")));
    assert!(e.is_err());
    assert_eq!(d.contenu(), ["reglages.json"]);
    assert_eq!(charger_reglages(&d.fichier()).0.adresse, 20);
    // remplacement d'un fichier existant
    ecrire_reglages(&d.fichier(), &nouveau).unwrap();
    assert_eq!(charger_reglages(&d.fichier()).0.adresse, 99);
    assert_eq!(d.contenu(), ["reglages.json"]);
}

#[test]
fn composition_recue_de_l_interface_validee() {
    // l'interface envoie les réglages en JSON : une position hors plage est neutralisée
    let r: Reglages = serde_json::from_value(json!({
        "version": 1, "port": "", "liaison": "envoi_seul", "adresse": 20, "delai_verif": 13,
        "maintenir": true, "theme": "system", "journal_ouvert": false,
        "composition": {"heure": 99, "destination": 26}
    }))
    .unwrap();
    assert_eq!(r.composition.get("heure"), None);
    assert_eq!(r.composition.get("destination"), Some(26));
}
