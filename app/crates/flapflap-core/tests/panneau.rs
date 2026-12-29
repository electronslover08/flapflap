//! Le tableau courant : Sierre à l'octet, fichiers importés et leurs refus,
//! gares publiques, choix enregistré, vue de l'interface.

mod fictif;

use fictif::{hautepierre, lire, valbourg};
use flapflap_core::cotapi::{hexa, ADRESSE_DEFAUT};
use flapflap_core::panneau::*;
use flapflap_core::tables::{champs, tables};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

struct Dossier(PathBuf);

impl Dossier {
    fn new(nom: &str) -> Self {
        let d = std::env::temp_dir().join(format!("flapflap-panneau-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Dossier(d)
    }
    fn ecrire(&self, nom: &str, contenu: impl AsRef<[u8]>) -> PathBuf {
        let c = self.0.join(nom);
        std::fs::write(&c, contenu).unwrap();
        c
    }
}

impl Drop for Dossier {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn choix(id: &str, gare: &str, voie: Option<&str>, type_panneau: &str) -> ChoixPanneau {
    ChoixPanneau { id: id.into(), gare: gare.into(), voie: voie.map(Into::into), type_panneau: type_panneau.into(), textes: false }
}

// ------------------------------------------------------------------ Sierre
#[test]
fn sierre_a_l_octet() {
    let p = Panneau::sierre();
    let trame = |positions: &[i32]| hexa(&p.message(ADRESSE_DEFAUT, positions).unwrap());
    assert_eq!(trame(&p.positions_bini().unwrap()), "01 12 30 32 30 02 0C 20 20 20 20 20 20 24 22 04");
    assert_eq!(trame(&p.neutres()), "01 12 30 32 30 02 0C 20 20 20 20 20 20 20 20 04");
    assert_eq!(p.textes(&p.positions_bini().unwrap()).to_string(), "Ne montez pas, svpl.");
    assert_eq!(p.r4_attendu(), tables().config_r4_attendue);
    assert!(p.est_sierre() && p.ordre_prouve && p.etat == EtatPanneau::Essaye);
    assert_eq!((p.id_api, p.voie.as_deref()), (Some(8501509), Some("3")));
    assert_eq!(p.nom().to_string(), "Sierre/Siders, voie 3");
}

#[test]
fn sierre_reprend_les_tables() {
    let p = Panneau::sierre();
    assert_eq!(p.modules.len(), champs().len());
    for (m, c) in p.modules.iter().zip(champs()) {
        assert_eq!((&m.cle, m.positions, m.neutre() as i32), (&c.cle, c.positions, c.neutre()));
        assert_eq!(m.nom, c.nom());
        assert_eq!(m.obsoletes, c.obsoletes);
        for pos in 0..c.positions {
            assert_eq!(m.texte(pos), c.texte(pos), "{} {pos}", c.cle);
        }
    }
    assert_eq!(p.modules.iter().map(|m| m.obsoletes.len()).sum::<usize>(), 88);
    // l'heure et la minute se retrouvent par leur texte
    assert_eq!((p.position_heure(22), p.position_minute(28), p.position_minute(0)), (Some(22), Some(58), Some(30)));
    // le dessin reste celui de la 0.7.0
    let places: Vec<_> = p.modules.iter().map(|m| (m.x_mm, m.y_mm, m.largeur_mm)).collect();
    assert_eq!(places[..4], [(0, 0, 150), (153, 0, 150), (388, 0, 350), (744, 0, 738)]);
    assert_eq!(places[7], (744, 300, 738));
}

/// Toutes les palettes s'envoient, obsolètes comprises.
#[test]
fn une_palette_obsolete_s_envoie() {
    let p = Panneau::sierre();
    for m in &p.modules {
        for &o in &m.obsoletes {
            let mut positions = p.neutres();
            positions[m.rang] = o as i32;
            p.message(ADRESSE_DEFAUT, &positions).unwrap();
        }
    }
    // recherche : la valable d'abord, l'obsolète si elle est seule
    let v = lire(&valbourg());
    let d = v.module("destination").unwrap();
    assert_eq!(d.position_du_texte("Hautepierre"), Some(30));
    assert_eq!(d.position_du_texte("Vieux-Moulin"), Some(32));
    assert!(d.est_obsolete(32) && !d.est_obsolete(30));
    assert_eq!(d.position_du_texte("Vieux-Moulins"), None);
}

/// État changé à la main : il compte partout, le tableau d'origine ne bouge
/// pas, et un choix égal à l'état d'origine n'est pas gardé.
#[test]
fn palettes_rendues_obsoletes_ou_valables() {
    let origine = lire(&valbourg());
    let mut p = (*origine).clone();
    // Hautepierre : 3 périmée, 30 valable ; l'utilisateur dit l'inverse
    p.definir_obsolete("destination", 3, Some(false)).unwrap();
    p.definir_obsolete("destination", 30, Some(true)).unwrap();
    let d = p.module("destination").unwrap();
    assert_eq!((d.est_obsolete(3), d.est_obsolete(30), d.position_du_texte("Hautepierre")), (false, true, Some(3)));
    let vue = serde_json::to_value(p.vue(false, None)).unwrap();
    assert_eq!(vue["obsoletes"]["destination"], json!([30, 32]), "état effectif");
    assert_eq!(vue["obsoletes_perso"], json!({ "destination": { "3": false, "30": true } }));
    // enregistré puis relu
    let relu: ObsoletesPerso = serde_json::from_value(vue["obsoletes_perso"].clone()).unwrap();
    let mut q = (*origine).clone();
    assert_eq!(q.appliquer_obsoletes(&relu), vec![]);
    assert_eq!(q, p);
    // elle s'envoie toujours
    let mut positions = p.neutres();
    positions[d.rang] = 30;
    p.message(ADRESSE_DEFAUT, &positions).unwrap();

    // retour à l'origine, des trois façons
    p.definir_obsolete("destination", 3, None).unwrap();
    assert_eq!(p.obsoletes_perso(), ObsoletesPerso::from([("destination".into(), [(30, true)].into())]));
    p.definir_obsolete("destination", 30, Some(false)).unwrap();
    assert_eq!(p, *origine);
    q.retablir_obsoletes();
    assert_eq!(q, *origine);

    // une palette sans texte connu se marque aussi, pas la bleue
    p.definir_obsolete("via1", 40, Some(true)).unwrap();
    for (module, position) in [("via1", 61), ("via1", 62), ("heure", 39), ("via9", 1)] {
        assert_eq!(p.definir_obsolete(module, position, Some(true)).unwrap_err().cle, "panneau.obsolete_inconnue");
    }
    assert_eq!(p.obsoletes_perso().len(), 1);
}

/// BINI est strict, même pour un choix fait à la main.
#[test]
fn bini_impossible_si_une_de_ses_palettes_devient_obsolete() {
    let mut p = (**Panneau::sierre()).clone();
    p.definir_obsolete("destination", 1, Some(true)).unwrap();
    assert_eq!(p.positions_bini(), None);
    let raison = p.raison_bini().unwrap().to_string();
    assert_eq!(raison, "BINI impossible : palette marquée obsolète par toi (svpl.). Décoche « Obsolète » dans sa liste.");
    p.definir_obsolete("via2", 3, Some(true)).unwrap();
    assert!(p.raison_bini().unwrap().to_string().contains("(Ne montez pas, svpl.)"));
    p.retablir_obsoletes();
    assert_eq!((p.raison_bini(), p.positions_bini()), (None, Panneau::sierre().positions_bini()));
    // le tableau intégré, partagé, n'a pas bougé
    assert!(Panneau::sierre().obsoletes_perso().is_empty());
}

/// Un catalogue réimporté a changé : les choix qui n'ont plus de palette sont
/// ignorés et signalés, les autres restent.
#[test]
fn choix_ignores_apres_un_reimport() {
    let mut v = valbourg();
    v["modules"][3]["cle"] = json!("via_a");
    v["modules"][6]["obsoletes"] = json!([3, 30, 32]); // la doc donne maintenant raison à l'utilisateur
    let mut p = (*lire(&v)).clone();
    let choix = ObsoletesPerso::from([
        ("destination".into(), [(3, false), (30, true)].into()),
        ("heure".into(), [(45, true)].into()),
        ("via1".into(), [(12, true)].into()),
    ]);
    let ignores: Vec<String> = p.appliquer_obsoletes(&choix).iter().map(ToString::to_string).collect();
    assert_eq!(ignores, [
        "Valbourg : pas de palette n° 45 à marquer dans le module « heure », choix « obsolète ou valable » ignoré",
        "Valbourg : pas de palette n° 12 à marquer dans le module « via1 », choix « obsolète ou valable » ignoré",
    ]);
    assert_eq!(p.obsoletes_perso(), ObsoletesPerso::from([("destination".into(), [(3, false)].into())]));
}

// ------------------------------------------------------------------ fichiers
#[test]
fn fichier_valable() {
    let p = lire(&valbourg());
    assert_eq!((p.modules.len(), p.type_panneau.as_str(), p.voie.as_deref()), (7, "P5(3)", None));
    let noms: Vec<String> = p.modules.iter().map(|m| m.nom.to_string()).collect();
    assert_eq!(noms, ["Heure", "Minute", "Catégorie", "Via 1", "Remarque", "Via 2", "Destination"]);
    // hauteur sur la façade reprise du type
    assert_eq!(p.modules.iter().map(|m| m.y_mm).collect::<Vec<_>>(), [0, 0, 0, 157, 157, 314, 314]);
    assert_eq!(p.textes(&p.positions_bini().unwrap()).to_string(), "Accès interdit, merci");
    assert_eq!(p.texte_position(3, 40).to_string(), "n° 40", "texte inconnu : son numéro");
    assert_eq!(p.r4_attendu(), "4666666");
    let q = lire(&hautepierre());
    assert_eq!((q.raison_bini().unwrap().cle.as_str(), q.positions_bini()), ("affichage.bini_absent", None));
}

/// Le mot de la plaque vient de la gare ; sans preuve, il n'y en a pas.
#[test]
fn mot_de_la_plaque_de_voie() {
    let mot = |p: &Panneau| p.vue(true, None).mot_voie;
    assert_eq!(mot(Panneau::sierre()).as_deref(), Some("Voie"));
    // voies 1 et 2 de Sierre : même gare, même mot (gares.json)
    assert_eq!(mot(&Panneau::generique("P5v(3)", "Sierre/Siders", Some("2")).unwrap()).as_deref(), Some("Voie"));
    assert_eq!(mot(&Panneau::generique("P5v(2)", "Visp", Some("1")).unwrap()).as_deref(), Some("Gleis"));
    assert_eq!(mot(&Panneau::generique("P5v(3)", "Sion", Some("1")).unwrap()).as_deref(), Some("Voie"));
    // gare bilingue, mot pas confirmé : la plaque reste sans mot
    assert_eq!(mot(&Panneau::generique("P5v(3)", "Biel/Bienne", Some("1")).unwrap()), None);
    assert_eq!(mot(&lire(&valbourg())), None);
}

/// Une autre gare a peut-être vraiment deux faces : ses relectures restent
/// montrées et contrôlées en entier. Lignes de la 0.8.2, mot pour mot.
#[test]
fn deux_faces_ailleurs_qu_a_sierre() {
    let p = lire(&valbourg());
    let textes = |q: &str, r: &str| p.formater_reponses(&[q.into()], &[r.into()]).iter().map(ToString::to_string).collect::<Vec<_>>();
    let n = p.modules.len();
    let (zeros, uns, bleu, vide) = ("0".repeat(n), "1".repeat(n), " ".repeat(n), "`".repeat(n));
    assert_eq!(textes("S0", "S0H"), ["  S0 = 'H' : AD : au moins une palette mal positionnée"]);
    assert_eq!(
        textes("R1", &format!("{zeros}\n{uns}")),
        [
            "  R1 (0 = palette OK, 1 = mal positionnée) :".to_owned(),
            format!("    Face 1 : « {zeros} »"),
            format!("    Face 2 : « {uns} »"),
            "    -> face 1 juste ; l'erreur de la face 2 est normale si ce tableau n'a qu'une face.".into(),
        ]
    );
    let r2 = textes("R2", &format!("{bleu}\n{vide}"));
    assert_eq!(r2.len(), 1 + 1 + n + 2);
    assert_eq!(r2[1], format!("  Face 1 : codes « {bleu} »"));
    assert_eq!(r2[n + 2..], [format!("  Face 2 : codes « {vide} »"), "    (aucun module sur cette face)".into()]);
    let r4 = p.r4_attendu();
    let lignes = textes("R4", &format!("{r4}\n{r4}"));
    assert!(lignes[1].starts_with("    Face 1 : ") && lignes[2].starts_with("    Face 2 : "), "{lignes:?}");
    assert_eq!(lignes[3], "    -> contrôleur configuré pour 2 faces ; seule la face 1 est envoyée.");
    assert_eq!(textes("R4", &r4)[2], "    -> contrôleur configuré pour 1 face.");
}

/// Zone gauche, texte et cartouche forment un seul texte : une palette peut
/// n'avoir que sa zone gauche.
#[test]
fn palette_a_zone_gauche() {
    let mut v = valbourg();
    let palettes = &mut v["modules"][2]["palettes"];
    palettes["10"] = json!({
        "texte": "", "fond": "#2d327d", "couleur_texte": "#ffffff", "italique": false, "oeil": false,
        "zone_gauche": "Z 7", "zone_gauche_fond": "#FFCC00", "zone_gauche_texte": "#101010",
    });
    palettes["11"] = palettes["10"].clone();
    (palettes["11"]["texte"], palettes["11"]["cartouche"]) = (json!("Tortillard"), json!("bis"));
    let p = lire(&v);
    let m = &p.modules[2];
    assert_eq!((m.texte(10), m.texte(11)), (Some("Z 7"), Some("Z 7 Tortillard bis")));
    assert_eq!((m.position_du_texte("Z 7"), m.position_du_texte("Tortillard")), (Some(10), None));
    assert_eq!(p.texte_position(2, 10).to_string(), "Z 7", "au journal : son texte, pas « palette vide »");
    let vue = serde_json::to_value(p.vue(false, None)).unwrap();
    let vue = &vue["palettes"]["categorie"];
    assert_eq!((&vue[10]["zone_gauche_fond"], &vue[10]["zone_gauche_texte"]), (&json!("#FFCC00"), &json!("#101010")));
    assert_eq!((&vue[4]["zone_gauche_fond"], &vue[4]["zone_gauche_texte"]), (&json!(null), &json!(null)), "facultatifs");
    // couleurs fausses, et zone gauche sur la palette bleue : refusées
    for champ in ["zone_gauche_fond", "zone_gauche_texte"] {
        let mut faux = v.clone();
        faux["modules"][2]["palettes"]["10"][champ] = json!("jaune");
        let e = Panneau::lire(&faux).unwrap_err();
        assert!(e.iter().any(|m| m.cle == "panneau.erreur.palette" && m.to_string().contains(champ)), "{e:?}");
    }
    v["modules"][2]["palettes"]["61"] = v["modules"][2]["palettes"]["10"].clone();
    assert_eq!(Panneau::lire(&v).unwrap_err()[0].cle, "panneau.erreur.position");
}

/// `suppression` et `familles` : facultatifs ; chaque palette désignée doit être
/// imprimée, obsolète ou non.
#[test]
fn palettes_designees_par_le_fichier() {
    let p = lire(&valbourg());
    assert!(p.suppression.is_empty() && p.modules.iter().all(|m| m.familles.is_empty()), "absents");
    let mut v = valbourg();
    v["suppression"] = json!([{ "module": "remarque", "position": 7 }, { "module": "categorie", "position": 5 }]);
    v["modules"][2]["familles"] = json!({ "RZ": 4, "NB": 5 }); // 5 : obsolète
    v["modules"][3]["familles"] = json!({});
    let p = lire(&v);
    assert_eq!(p.suppression.iter().map(|x| (x.module.as_str(), x.position)).collect::<Vec<_>>(), [("remarque", 7), ("categorie", 5)]);
    assert_eq!(p.modules[2].familles, [("RZ".to_owned(), 4), ("NB".to_owned(), 5)].into());
    (v["suppression"], v["modules"][2]["familles"]) = (json!(null), json!(null));
    assert!(lire(&v).suppression.is_empty());

    let refus = |abimer: fn(&mut Value)| {
        let mut v = valbourg();
        abimer(&mut v);
        Panneau::lire(&v).unwrap_err().iter().map(ToString::to_string).collect::<Vec<_>>().join(" | ")
    };
    // position sans texte, hors plage ou bleue ; module inconnu
    assert_eq!(
        refus(|v| v["suppression"] = json!([{ "module": "remarque", "position": 7 }, { "module": "remarque", "position": 8 }])),
        "« suppression » : remarque n'a pas de palette imprimée n° 8"
    );
    assert!(refus(|v| v["suppression"] = json!([{ "module": "remarque", "position": 61 }])).contains("n° 61"));
    assert!(refus(|v| v["suppression"] = json!([{ "module": "via9", "position": 7 }])).contains("via9"));
    assert_eq!(refus(|v| v["modules"][2]["familles"] = json!({ "RZ": 62 })), "« familles.RZ » : categorie n'a pas de palette imprimée n° 62");
    // mauvaise forme, ou module qui n'est pas une catégorie
    assert_eq!(refus(|v| v["suppression"] = json!({ "module": "remarque", "position": 7 })), "« suppression » absent ou invalide");
    assert_eq!(refus(|v| v["modules"][2]["familles"] = json!({ "RZ": "4" })), "« modules[2].familles » absent ou invalide");
    assert_eq!(refus(|v| v["modules"][3]["familles"] = json!({ "RZ": 12 })), "« modules[3].familles » absent ou invalide");
}

#[test]
fn essaye_est_reserve_et_la_source_est_oubliee() {
    let mut v = valbourg();
    v["etat"] = json!("essaye");
    v["source"] = json!({ "document": "SECRET-DE-TEST" });
    let p = lire(&v);
    assert_eq!(p.etat, EtatPanneau::NonControle);
    assert!(!format!("{p:?}").contains("SECRET-DE-TEST"));
    assert!(!serde_json::to_string(&p.vue(false, None)).unwrap().contains("SECRET-DE-TEST"));
}

/// Un défaut à la fois : le fichier est refusé, avec sa raison.
#[test]
fn chaque_defaut_est_refuse_avec_sa_raison() {
    type Defaut = (&'static str, &'static str, fn(&mut Value));
    let defauts: &[Defaut] = &[
        ("schéma futur", "panneau.erreur.schema", |v| v["schema"] = json!(2)),
        ("schéma absent", "panneau.erreur.champ", |v| drop(v.as_object_mut().unwrap().remove("schema"))),
        ("identifiant réservé", "panneau.erreur.reserve", |v| v["id"] = json!("sierre-voie-3")),
        ("sortie du dossier", "panneau.erreur.identifiant", |v| v["id"] = json!("../../reglages")),
        ("majuscules", "panneau.erreur.identifiant", |v| v["id"] = json!("Valbourg")),
        ("gare vide", "panneau.erreur.champ", |v| v["gare"] = json!("  ")),
        ("type inconnu", "panneau.erreur.type", |v| v["type"] = json!("P9(9)")),
        ("type à lettres", "panneau.erreur.type", |v| v["type"] = json!("P11ev(6)")),
        ("voies en nombres", "panneau.erreur.champ", |v| v["voies"] = json!([1, 2])),
        ("voie double", "panneau.erreur.champ", |v| v["voies"] = json!(["1", "1"])),
        ("voies absentes", "panneau.erreur.champ", |v| drop(v.as_object_mut().unwrap().remove("voies"))),
        ("état inconnu", "panneau.erreur.champ", |v| v["etat"] = json!("sûr")),
        ("ordre absent", "panneau.erreur.champ", |v| drop(v.as_object_mut().unwrap().remove("ordre_prouve"))),
        ("aucun module", "panneau.erreur.modules", |v| v["modules"] = json!([])),
        ("clé double", "panneau.erreur.cle_double", |v| v["modules"][3]["cle"] = json!("via2")),
        ("clé invalide", "panneau.erreur.cle", |v| v["modules"][3]["cle"] = json!("Via 1")),
        ("rang double", "panneau.erreur.rangs", |v| v["modules"][3]["rang"] = json!(2)),
        ("rang manquant", "panneau.erreur.rangs", |v| v["modules"][6]["rang"] = json!(9)),
        ("80 positions", "panneau.erreur.positions", |v| v["modules"][3]["positions"] = json!(80)),
        ("table fausse", "panneau.erreur.table", |v| v["modules"][3]["table"] = json!("40")),
        ("neutre ailleurs", "panneau.erreur.neutre", |v| v["modules"][3]["neutre"] = json!(0)),
        ("fonction inconnue", "panneau.erreur.champ", |v| v["modules"][3]["fonction"] = json!("horloge")),
        ("palette hors plage", "panneau.erreur.position", |v| v["modules"][3]["palettes"]["62"] = v["modules"][3]["palettes"]["12"].clone()),
        ("numéro écrit deux fois", "panneau.erreur.position", |v| v["modules"][3]["palettes"]["012"] = v["modules"][3]["palettes"]["12"].clone()),
        ("texte sur le neutre", "panneau.erreur.position", |v| v["modules"][3]["palettes"]["61"] = v["modules"][3]["palettes"]["12"].clone()),
        ("couleur invalide", "panneau.erreur.palette", |v| v["modules"][3]["palettes"]["12"]["fond"] = json!("bleu")),
        ("texte absent", "panneau.erreur.palette", |v| v["modules"][3]["palettes"]["12"]["texte"] = json!(null)),
        ("obsolète hors plage", "panneau.erreur.position", |v| v["modules"][3]["obsoletes"] = json!([61])),
        ("obsolètes absentes", "panneau.erreur.champ", |v| drop(v["modules"][3].as_object_mut().unwrap().remove("obsoletes"))),
        ("R4 contraire", "panneau.erreur.r4", |v| v["r4_attendu"] = json!("4646666")),
        ("BINI sans palette", "panneau.erreur.bini_absente", |v| v["bini"][0]["position"] = json!(50)),
        ("BINI sans module", "panneau.erreur.bini_absente", |v| v["bini"][0]["module"] = json!("via9")),
        ("BINI obsolète", "panneau.erreur.bini_obsolete", |v| v["bini"][0]["position"] = json!(21)),
        ("BINI double", "panneau.erreur.bini_double", |v| v["bini"][1] = json!({ "module": "via2", "position": 20 })),
        ("BINI absent", "panneau.erreur.champ", |v| drop(v.as_object_mut().unwrap().remove("bini"))),
    ];
    for (nom, cle, abimer) in defauts {
        let mut v = valbourg();
        abimer(&mut v);
        let e = Panneau::lire(&v).expect_err(nom);
        assert!(e.iter().any(|m| m.cle == *cle), "{nom} : {cle} attendu, reçu {:?}", e.iter().map(ToString::to_string).collect::<Vec<_>>());
        // chaque raison se lit : aucun paramètre oublié
        assert!(e.iter().all(|m| !m.to_string().contains('{')), "{nom} : {e:?}");
    }
    for v in [json!(null), json!([]), json!("x")] {
        assert_eq!(Panneau::lire(&v).unwrap_err()[0].cle, "panneau.erreur.contenu");
    }
}

#[test]
fn dossier_relu_fichier_par_fichier() {
    let d = Dossier::new("dossier");
    assert_eq!(charger_dossier(&d.0.join("absent")), (vec![], vec![]), "rien n'a encore été importé");
    d.ecrire("valbourg-1.json", valbourg().to_string());
    d.ecrire("mauvais-nom.json", hautepierre().to_string());
    d.ecrire("casse.json", "{ pas du json");
    d.ecrire("notes.txt", "ignoré");
    let (panneaux, refus) = charger_dossier(&d.0);
    assert_eq!(panneaux.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["valbourg-1"]);
    let refus: Vec<String> = refus.iter().map(ToString::to_string).collect();
    assert_eq!(refus.len(), 2, "{refus:?}");
    assert!(refus[0].starts_with("casse.json : "), "{refus:?}");
    assert_eq!(refus[1], "mauvais-nom.json : le fichier doit s'appeler hautepierre-ouest.json");
}

#[test]
fn import_valide_un_par_un_et_ecrit_sous_l_identifiant() {
    let (source, dest) = (Dossier::new("source"), Dossier::new("dest"));
    let mut double = valbourg();
    double["gare"] = json!("Autre Valbourg");
    let mut reserve = valbourg();
    reserve["id"] = json!("sierre-voie-3");
    let avec_bom = [b"\xEF\xBB\xBF".as_slice(), hautepierre().to_string().as_bytes()].concat();
    source.ecrire("a.json", valbourg().to_string());
    source.ecrire("b.json", double.to_string());
    source.ecrire("c.json", reserve.to_string());
    source.ecrire("d.JSON", avec_bom);
    let destination = dest.0.join("panneaux");
    let (importes, refuses) = importer(&fichiers_json(&source.0).unwrap(), &destination);
    assert_eq!(importes, ["valbourg-1", "hautepierre-ouest"]);
    let refuses: Vec<String> = refuses.iter().map(ToString::to_string).collect();
    assert_eq!(refuses, [
        "b.json : identifiant « valbourg-1 » déjà lu dans un autre fichier",
        "c.json : identifiant « sierre-voie-3 » réservé (tableau intégré, application ou Windows)",
    ]);
    // relu tel quel, sans fichier temporaire restant
    let (relus, erreurs) = charger_dossier(&destination);
    assert_eq!((relus.len(), erreurs), (2, vec![]));
    assert_eq!(std::fs::read_dir(&destination).unwrap().count(), 2);
    assert_eq!(relus[1].gare, "Valbourg");
    // un nouvel import remplace
    let (importes, _) = importer(&[source.0.join("b.json")], &destination);
    assert_eq!(importes, ["valbourg-1"]);
    assert_eq!(charger_dossier(&destination).0[1].gare, "Autre Valbourg");
}

// ------------------------------------------------------------------ gares
/// Les 113 gares se choisissent, voie par voie ; les types hors portée sont
/// dans la liste, avec leur raison.
/// Une clé écrite deux fois : le fichier dit deux choses, il est refusé (la
/// seconde remplaçait la première sans rien dire).
#[test]
fn cles_en_double_refusees() {
    let texte = valbourg().to_string();
    assert!(Panneau::lire_octets(texte.as_bytes()).is_ok());
    let palette = r##""12":{"couleur_texte":"#ffffff","fond":"#2d327d","italique":false,"oeil":false,"texte":"AUTRE"},"12":{"##;
    for (avant, apres) in [("\"12\":{", palette), ("\"gare\":\"Valbourg\"", "\"gare\":\"Valbourg\",\"gare\":\"Autre\"")] {
        let double = texte.replacen(avant, apres, 1);
        assert_ne!(double, texte);
        let raisons = Panneau::lire_octets(double.as_bytes()).unwrap_err();
        assert_eq!(raisons.len(), 1);
        assert_eq!(raisons[0].cle, "theme.erreur.json");
        assert!(raisons[0].to_string().contains("duplicate key"), "{}", raisons[0]);
    }
}

/// Un fichier démesuré est refusé en une phrase lisible.
#[test]
fn refus_d_un_fichier_demesure() {
    let d = Dossier::new("demesure");
    let dest = d.0.join("panneaux");
    let refus = |v: &Value| {
        let source = d.ecrire("source.json", v.to_string());
        let (importes, refus) = importer(&[source], &dest);
        assert!(importes.is_empty());
        assert_eq!(refus.len(), 1);
        refus[0].to_string()
    };
    let mut v = valbourg();
    for i in 0..30_000 {
        v["modules"][3]["palettes"][format!("x{i:05}")] = json!({});
    }
    let texte = refus(&v);
    assert!(texte.contains("x00019") && !texte.contains("x00020") && texte.ends_with("et 29980 autres raisons"), "{texte}");
    assert!(texte.len() < 2000, "{} octets", texte.len());
    // 20 raisons : toutes citées ; 21 : « et 1 autre raison »
    for (n, fin) in [(20, "x00019 hors plage 0-60"), (21, "et 1 autre raison")] {
        let mut v = valbourg();
        for i in 0..n {
            v["modules"][3]["palettes"][format!("x{i:05}")] = json!({});
        }
        assert!(refus(&v).ends_with(fin), "{}", refus(&v));
    }
    let mut v = valbourg();
    v["source"] = json!("x".repeat(TAILLE_MAX as usize));
    assert!(refus(&v).contains("fichier trop gros"));
}

/// « com1.json » peut ouvrir le port série : ces noms, celui de Sierre et celui
/// d'un choix à refaire ne sont pas des tableaux.
#[test]
fn identifiants_reserves() {
    let mut reserves: Vec<String> = ["con", "prn", "aux", "nul", SIERRE, ID_A_CHOISIR].map(str::to_owned).to_vec();
    reserves.extend((1..=9).flat_map(|n| [format!("com{n}"), format!("lpt{n}")]));
    for id in reserves {
        let mut v = valbourg();
        v["id"] = json!(id);
        let raisons = Panneau::lire(&v).unwrap_err();
        assert_eq!(raisons.iter().map(|m| m.cle.as_str()).collect::<Vec<_>>(), ["panneau.erreur.reserve"], "{id}");
        assert_eq!(est_id_panneau(&id), id == SIERRE || id == ID_A_CHOISIR, "{id}");
    }
    for id in ["com", "com0", "com10", "lpt12", "nul-1", "console", "auxerre"] {
        let mut v = valbourg();
        v["id"] = json!(id);
        assert!(est_id_panneau(id) && Panneau::lire(&v).is_ok(), "{id}");
    }
}

/// L'accord porte sur une disposition : ordre, place et nombre de palettes la
/// changent ; des textes, une voie ou une palette obsolète, non.
#[test]
fn cle_d_une_disposition() {
    let cle = |v: &Value| lire(v).cle_ordre();
    let base = hautepierre();
    let depart = cle(&base);
    assert!(est_cle_ordre(&depart) && depart.starts_with(&format!("{}-", lire(&base).id)), "{depart}");
    let mut textes = base.clone();
    textes["modules"][3]["palettes"]["1"] = textes["modules"][0]["palettes"]["1"].clone();
    textes["ordre_prouve"] = json!(true);
    assert_eq!(cle(&textes), depart);
    assert_eq!(Panneau::clone(&lire(&base)).avec_voie(Some("2")).unwrap().cle_ordre(), depart);

    let n = base["modules"].as_array().unwrap().len();
    let mut echange = base.clone();
    echange["modules"].as_array_mut().unwrap().swap(n - 1, n - 2);
    for (i, m) in echange["modules"].as_array_mut().unwrap().iter_mut().enumerate() {
        m["rang"] = json!(i);
    }
    let mut places = base.clone();
    let lieu = |v: &Value, i: usize| (v["modules"][i]["ligne"].clone(), v["modules"][i]["x_mm"].clone());
    let (a, b) = (lieu(&base, n - 1), lieu(&base, n - 2));
    (places["modules"][n - 2]["ligne"], places["modules"][n - 2]["x_mm"]) = a;
    (places["modules"][n - 1]["ligne"], places["modules"][n - 1]["x_mm"]) = b;
    let mut nombre = base.clone();
    let m = (0..n).find(|&i| base["modules"][i]["positions"] == 62).unwrap();
    nombre["modules"][m]["positions"] = json!(40);
    nombre["modules"][m]["table"] = json!("40");
    nombre["modules"][m]["neutre"] = json!(39);
    nombre["modules"][m]["palettes"] = json!({});
    nombre["modules"][m]["obsoletes"] = json!([]);
    let mut autres = vec![depart];
    for v in [&mut echange, &mut places, &mut nombre] {
        v.as_object_mut().unwrap().remove("r4_attendu");
        autres.push(cle(v));
    }
    assert_eq!(autres.iter().collect::<BTreeSet<_>>().len(), 4, "{autres:?}");

    for faux in ["valbourg-1", "valbourg-1-0123456789abcde", "valbourg-1-0123456789ABCDEF", "-0123456789abcdef", "0123456789abcdef", "com1-0123456789abcdef", "a/b-0123456789abcdef"] {
        assert!(!est_cle_ordre(faux), "{faux}");
    }
    let long = "a".repeat(ID_MAX);
    assert!(est_cle_ordre(&format!("{long}-0123456789abcdef")) && !est_cle_ordre(&format!("{long}a-0123456789abcdef")));
}

#[test]
fn les_113_gares_se_choisissent() {
    let liste = lister(&[]);
    let gares: BTreeSet<&str> = liste.iter().map(|r| r.gare.as_str()).collect();
    assert_eq!(gares.len(), 113);
    let ids: BTreeSet<&str> = liste.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids.len(), liste.len());
    let (mut pris, mut refuses) = (BTreeSet::new(), BTreeSet::new());
    for r in &liste {
        let voies: Vec<Option<&str>> = match &r.voies {
            Some(v) => v.iter().map(|v| Some(v.as_str())).collect(),
            None => vec![None, Some("1")],
        };
        for voie in voies {
            let p = resoudre(&choix(&r.id, &r.gare, voie, &r.type_panneau), &[]);
            match &r.refus {
                Some(raison) => {
                    assert_eq!(p.unwrap_err(), *raison);
                    refuses.insert(r.type_panneau.as_str());
                    assert!(raison.to_string().starts_with("Non pris en charge : "), "{raison}");
                }
                None => {
                    let p = p.unwrap_or_else(|e| panic!("{} : {e}", r.id));
                    assert_eq!((p.id.as_str(), p.voie.as_deref()), (r.id.as_str(), voie));
                    p.message(ADRESSE_DEFAUT, &p.neutres()).unwrap();
                    let cles: BTreeSet<&str> = p.modules.iter().map(|m| m.cle.as_str()).collect();
                    assert_eq!(cles.len(), p.modules.len(), "{} : clés uniques", r.id);
                    assert!(cles.iter().all(|c| est_cle_module(c)));
                    let vue = p.vue(false, None);
                    assert_eq!(vue.raison_bini.is_none(), p.est_sierre());
                    pris.insert(r.type_panneau.as_str());
                }
            }
        }
    }
    assert_eq!(refuses.into_iter().collect::<Vec<_>>(), ["P0(2)", "P11ev(6)", "P6v(3)", "P7ev(5)", "P7v(5)", "TQ 6L"]);
    assert_eq!(pris.len(), 18);
    // l'ordre du message n'est prouvé que pour trois types
    let prouves: BTreeSet<String> = liste
        .iter()
        .filter(|r| r.refus.is_none())
        .map(|r| Panneau::generique(&r.type_panneau, &r.gare, None).unwrap_or_else(|_| (**Panneau::sierre()).clone()))
        .filter(|p| p.ordre_prouve)
        .map(|p| p.type_panneau)
        .collect();
    assert_eq!(prouves.into_iter().collect::<Vec<_>>(), ["P3v(2)", "P5v(3)", "PF5v(3)"]);
}

#[test]
fn la_voie_couverte_quitte_la_ligne_generique() {
    // Sierre voie 3 est intégrée : la ligne générique garde les voies 1 et 2
    let sierre: Vec<_> = lister(&[]).into_iter().filter(|r| r.gare == "Sierre/Siders").collect();
    assert_eq!(sierre.len(), 2);
    assert_eq!((sierre[0].id.as_str(), sierre[0].textes, sierre[0].bini), ("sierre-voie-3", true, true));
    assert_eq!(sierre[1].voies, Some(vec!["1".to_owned(), "2".to_owned()]));
    // un tableau importé avec textes, même gare et même type
    let mut v = valbourg();
    (v["gare"], v["type"], v["id_api"], v["voies"]) = (json!("Baden"), json!("P4v(2)"), json!(8503504), json!(["1", "3"]));
    let baden = |importes: &[Arc<Panneau>]| {
        let voies = |r: ResumePanneau| (r.id, r.voies.unwrap_or_default().join(","));
        lister(importes).into_iter().filter(|r| r.gare == "Baden").map(voies).collect::<Vec<_>>()
    };
    let ligne = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    assert_eq!(baden(&[lire(&v)]), [ligne("valbourg-1", "1,3"), ligne("baden-p4v2", "2"), ligne("baden-p4v3", "4,5")]);
    v["voies"] = json!(["1", "2", "3"]);
    assert_eq!(baden(&[lire(&v)]), [ligne("valbourg-1", "1,2,3"), ligne("baden-p4v3", "4,5")]);
}

#[test]
fn tableau_generique_sans_textes() {
    let p = Panneau::generique("P5v(3)", "Aarau", Some("4")).unwrap();
    let cles: Vec<&str> = p.modules.iter().map(|m| m.cle.as_str()).collect();
    assert_eq!(cles, ["heure", "minute", "retard", "autre1", "autre2", "autre3", "autre4", "autre5"]);
    assert_eq!(p.modules[4].nom.to_string(), "Module 2");
    assert_eq!((p.modules[1].x_mm, p.modules[3].x_mm, p.modules[7].y_mm), (162, 751, 314), "cotes du plan");
    assert!(!p.textes_connus() && !p.est_sierre());
    assert_eq!(p.raison_bini().unwrap().cle, "affichage.bini_sans_textes");
    assert_eq!(p.r4_attendu(), "46466666");
    // deux trains superposés : heure, puis heure 2
    let d = Panneau::generique("P3v(2) double", "Moutier", Some("5")).unwrap();
    assert_eq!((d.modules.len(), d.modules[6].cle.as_str(), d.modules[6].nom.to_string().as_str()), (12, "heure2", "Heure 2"));
    assert_eq!(d.modules[0].nom.to_string(), "Heure 1");
}

// ------------------------------------------------------------------ choix
#[test]
fn un_choix_perdu_n_est_jamais_sierre() {
    let importe = lire(&valbourg());
    let c = choix("valbourg-1", "Valbourg", Some("2"), "P5(3)");
    assert_eq!(resoudre(&c, std::slice::from_ref(&importe)).unwrap().voie.as_deref(), Some("2"));
    assert_eq!(resoudre(&c, &[]).unwrap_err().cle, "panneau.introuvable");
    let inconnue = choix("valbourg-1", "Valbourg", Some("9"), "P5(3)");
    assert_eq!(resoudre(&inconnue, &[importe]).unwrap_err().to_string(), "Valbourg : pas de tableau P5(3) voie 9.");
    assert_eq!(resoudre(&choix("aarau-p5v3", "Olten", None, "P5v(3)"), &[]).unwrap_err().cle, "panneau.introuvable");
    assert!(resoudre(&choix(SIERRE, "Sierre/Siders", Some("3"), "P5v(3)"), &[]).unwrap().est_sierre());

    let d = Dossier::new("choix");
    assert_eq!(charger(&d.0, &c).unwrap_err().cle, "panneau.introuvable");
    d.ecrire("valbourg-1.json", valbourg().to_string());
    assert_eq!(charger(&d.0, &c).unwrap().gare, "Valbourg");
    let mut faux = valbourg();
    faux["bini"][0]["position"] = json!(21);
    d.ecrire("valbourg-1.json", faux.to_string());
    assert_eq!(charger(&d.0, &c).unwrap_err().cle, "panneau.refuse");
    // un fichier nommé comme le tableau intégré ne le remplace pas
    d.ecrire("sierre-voie-3.json", valbourg().to_string());
    let s = charger(&d.0, &choix(SIERRE, "Sierre/Siders", Some("3"), "P5v(3)")).unwrap();
    assert!(Arc::ptr_eq(&s, Panneau::sierre()));
}

// ------------------------------------------------------------------ vue
/// Vue de Sierre pour l'interface : comparée à celle que l'interface construit
/// depuis flapflap.json. Régénérer :
/// `FLAPFLAP_ECRIRE_PANNEAU=1 cargo test -p flapflap-core --test panneau`.
#[test]
fn vue_de_sierre_pour_l_interface() {
    let chemin = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../donnees-test/panneau_sierre.json");
    let vue = serde_json::to_value(Panneau::sierre().vue(false, None)).unwrap();
    if std::env::var_os("FLAPFLAP_ECRIRE_PANNEAU").is_some() {
        std::fs::write(&chemin, serde_json::to_string(&vue).unwrap() + "\n").unwrap();
        return;
    }
    let attendu: Value = serde_json::from_str(&std::fs::read_to_string(chemin).expect("panneau_sierre.json")).unwrap();
    assert!(vue == attendu, "vue changée : FLAPFLAP_ECRIRE_PANNEAU=1 cargo test -p flapflap-core --test panneau");
    let t: Value = serde_json::from_str(include_str!("../../../tables/flapflap.json")).unwrap();
    for (cle, palettes) in t["palettes"].as_object().unwrap() {
        for (vue, dessin) in vue["palettes"][cle].as_array().unwrap().iter().zip(palettes.as_array().unwrap()) {
            let mut vue = vue.clone();
            assert_eq!(vue.as_object_mut().unwrap().remove("connue"), Some(json!(true)));
            // couleurs propres aux autres tableaux : jamais à Sierre
            for couleur in ["zone_gauche_fond", "zone_gauche_texte"] {
                assert_eq!(vue.as_object_mut().unwrap().remove(couleur), Some(Value::Null));
            }
            assert_eq!(vue, *dessin);
        }
    }
    assert_eq!(vue["ecritures"], json!(true));
    assert_eq!(vue["type"], json!("P5v(3)"));
}

#[test]
fn vue_d_un_tableau_importe() {
    let v = serde_json::to_value(lire(&valbourg()).vue(false, None)).unwrap();
    assert_eq!((&v["ecritures"], &v["ordre_confirme"], &v["lignes"], &v["bini"]), (&json!(false), &json!(true), &json!(3), &json!(true)));
    let via1 = v["palettes"]["via1"].as_array().unwrap();
    assert_eq!(via1.len(), 62);
    assert_eq!((&via1[12]["texte"], &via1[12]["connue"]), (&json!("Montclair"), &json!(true)));
    assert_eq!((&via1[11]["texte"], &via1[11]["connue"]), (&json!(""), &json!(false)));
    assert_eq!(via1[61]["connue"], json!(true));
    assert_eq!(v["obsoletes"]["destination"], json!([3, 32]));
    assert!(lire(&hautepierre()).vue(true, None).ordre_confirme);
    assert!(!lire(&hautepierre()).vue(false, None).ordre_confirme);
}
