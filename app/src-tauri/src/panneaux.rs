//! Commandes du tableau courant : liste, choix, aperçu, ordre des modules,
//! import d'un catalogue. Les tableaux importés sont dans
//! `%APPDATA%\FlapFlap\panneaux\` ; ils ne quittent jamais ce PC.

use flapflap_core::message::Message;
use flapflap_core::msg;
use flapflap_core::panneau::{self, ChoixPanneau, ObsoletesPerso, Panneau, PanneauVue, ResumePanneau, SIERRE};
use flapflap_core::preferences::{self, Chargement, Registre};
use flapflap_core::service::Service;
use flapflap_core::Niveau;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use tauri::{AppHandle, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::commandes::{bloquant, horodatage, Etat, Res};

/// Langue de l'interface (titre de la fenêtre).
pub struct Langue(Mutex<&'static str>);

impl Langue {
    pub fn new(langue: &'static str) -> Self {
        Langue(Mutex::new(langue))
    }

    pub fn definir(&self, langue: &'static str) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = langue;
    }

    pub fn actuelle(&self) -> &'static str {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Le choix du vrai matériel et celui du simulateur sont séparés.
fn cle_choix(simulateur: bool) -> &'static str {
    if simulateur {
        "panneau.choisi_simulateur"
    } else {
        "panneau.choisi"
    }
}

/// Au démarrage : reprend le tableau enregistré. S'il est introuvable, ou si
/// son choix n'a pas pu être lu, le service refuse toute opération jusqu'à un
/// nouveau choix ; les raisons sont rendues.
pub fn reprendre(service: &Service, dossier: &Path, lu: &Chargement, simulateur: bool) -> Vec<Message> {
    let prefs = &lu.preferences;
    let confirmes = preferences::obtenir(prefs, "panneau.ordres_confirmes").and_then(Value::as_array);
    service.ordres_confirmes(confirmes.into_iter().flatten().filter_map(Value::as_str).map(str::to_owned));
    // clé invalide : aucun choix, et la raison est dans les erreurs des préférences
    let obsoletes = preferences::obtenir(prefs, "panneau.obsoletes_perso").map(BTreeMap::<String, ObsoletesPerso>::deserialize);
    let mut raisons = reprendre_choix(service, dossier, lu, simulateur);
    match obsoletes {
        Some(Ok(choix)) => raisons.extend(service.obsoletes_enregistrees(choix)),
        Some(Err(e)) => raisons.push(msg!("brut", texte = e.to_string())),
        None => {}
    }
    raisons
}

fn reprendre_choix(service: &Service, dossier: &Path, lu: &Chargement, simulateur: bool) -> Vec<Message> {
    let cle = cle_choix(simulateur);
    // choix perdu (fichier ou valeur illisible) : son défaut serait Sierre, sans
    // que l'utilisateur l'ait choisi
    let choix = preferences::obtenir(&lu.preferences, cle).filter(|_| !lu.non_lues.contains(cle)).map(ChoixPanneau::deserialize);
    let Some(Ok(choix)) = choix else {
        service.bloquer(msg!("panneau.introuvable", id = "?"));
        return Vec::new(); // la raison est déjà dans les erreurs des préférences
    };
    if choix.id == SIERRE {
        return Vec::new();
    }
    match panneau::charger(dossier, &choix).and_then(|p| service.choisir_panneau(p)) {
        Ok(()) => Vec::new(),
        Err(raison) => {
            service.bloquer(msg!("panneau.introuvable", id = &choix.id));
            vec![raison]
        }
    }
}

pub fn vue_courante(service: &Service) -> PanneauVue {
    service.panneau().vue(service.ordre_accepte(), service.blocage())
}

/// Titre de la fenêtre : gare et voie, « SIMULATEUR » avec `--simulateur`.
/// Tableau introuvable : aucun nom, celui de Sierre n'est là que par défaut.
pub fn titre(service: &Service, simulateur: bool) -> Message {
    if service.blocage().is_some() {
        return if simulateur { msg!("fenetre.titre_sans_tableau_simulateur") } else { msg!("fenetre.titre_sans_tableau") };
    }
    titre_du_tableau(&service.panneau(), simulateur)
}

fn titre_du_tableau(panneau: &Panneau, simulateur: bool) -> Message {
    let gare = &panneau.gare;
    match (panneau.est_sierre(), &panneau.voie, simulateur) {
        (true, _, false) => msg!("fenetre.titre"),
        (true, _, true) => msg!("fenetre.titre_simulateur"),
        (false, Some(voie), false) => msg!("fenetre.titre_panneau", gare = gare, voie = voie),
        (false, Some(voie), true) => msg!("fenetre.titre_panneau_simulateur", gare = gare, voie = voie),
        (false, None, false) => msg!("fenetre.titre_panneau_sans_voie", gare = gare),
        (false, None, true) => msg!("fenetre.titre_panneau_sans_voie_simulateur", gare = gare),
    }
}

#[derive(Serialize)]
pub struct Liste {
    panneaux: Vec<ResumePanneau>,
    /// Fichiers du dossier refusés, avec leurs raisons.
    erreurs: Vec<Message>,
}

/// Relit le dossier à chaque appel : un fichier copié à la main compte aussi.
#[tauri::command]
pub async fn lister_panneaux(etat: State<'_, Etat>) -> Res<Liste> {
    let dossier = etat.chemins.panneaux.clone();
    bloquant(move || {
        let (importes, erreurs) = panneau::charger_dossier(&dossier);
        Ok(Liste { panneaux: panneau::lister(&importes), erreurs })
    })
    .await
}

#[tauri::command]
pub fn panneau_courant(etat: State<'_, Etat>) -> PanneauVue {
    vue_courante(&etat.service)
}

/// Enregistre le choix, puis change de tableau : une coupure juste après ne
/// ramène pas l'ancien. Un choix impossible à enregistrer ne change rien, au
/// lieu de laisser le lancement suivant revenir à l'ancien sans le dire.
fn choisir(service: &Service, registre: &Registre, dossier: &Path, simulateur: bool, choix: &ChoixPanneau) -> Res<PanneauVue> {
    service.choisir_panneau_apres(panneau::charger(dossier, choix)?, || {
        registre.choisir(cle_choix(simulateur), choix, &horodatage()).map_err(|raison| {
            let refus = msg!("panneau.choix_non_enregistre", raison = raison);
            service.consigner(refus.clone(), Niveau::Alerte);
            refus
        })
    })?;
    Ok(vue_courante(service))
}

/// Change de tableau (refusé si connecté) et enregistre le choix.
#[tauri::command]
pub async fn choisir_panneau(etat: State<'_, Etat>, window: WebviewWindow, choix: ChoixPanneau) -> Res<PanneauVue> {
    let dossier = etat.chemins.panneaux.clone();
    let (service, registre) = (Arc::clone(&etat.service), Arc::clone(&etat.registre));
    let simulateur = etat.demarrage.simulateur;
    let vue = bloquant(move || choisir(&service, &registre, &dossier, simulateur, &choix)).await?;
    let _ = window.set_title(&titre(&etat.service, etat.demarrage.simulateur).rendre(etat.langue.actuelle()));
    Ok(vue)
}

/// Le même dessin, sans rien changer.
#[tauri::command]
pub async fn apercu_panneau(etat: State<'_, Etat>, choix: ChoixPanneau) -> Res<PanneauVue> {
    let dossier = etat.chemins.panneaux.clone();
    let service = Arc::clone(&etat.service);
    bloquant(move || {
        let p = service.avec_obsoletes(panneau::charger(&dossier, &choix)?);
        Ok(p.vue(service.est_confirme(&p), None))
    })
    .await
}

/// L'utilisateur accepte l'ordre et le nombre de palettes supposés du tableau
/// courant (l'interface ajoute `cle_ordre` à `panneau.ordres_confirmes`).
#[tauri::command]
pub fn confirmer_ordre(etat: State<'_, Etat>) {
    etat.service.confirmer_ordre();
}

/// Rend une palette du tableau courant obsolète, valable, ou à son état
/// d'origine (null). L'interface enregistre `obsoletes_perso` de la vue rendue
/// dans `panneau.obsoletes_perso`.
#[tauri::command]
pub async fn definir_obsolete(etat: State<'_, Etat>, module: String, position: usize, obsolete: Option<bool>) -> Res<PanneauVue> {
    let service = Arc::clone(&etat.service);
    // hors du fil de la fenêtre : un changement de tableau peut tenir le verrou
    bloquant(move || service.definir_obsolete(&module, position, obsolete).map(|()| vue_courante(&service))).await
}

/// Toutes les palettes du tableau courant à leur état d'origine.
#[tauri::command]
pub async fn retablir_obsoletes(etat: State<'_, Etat>) -> Res<PanneauVue> {
    let service = Arc::clone(&etat.service);
    bloquant(move || service.retablir_obsoletes().map(|()| vue_courante(&service))).await
}

#[derive(Serialize)]
pub struct ImportCatalogue {
    /// Identifiants des tableaux copiés.
    importes: Vec<String>,
    refuses: Vec<Message>,
}

/// Importe un dossier ou plusieurs fichiers JSON choisis par l'utilisateur ;
/// null si la boîte est fermée.
#[tauri::command]
pub async fn importer_catalogue(
    etat: State<'_, Etat>,
    app: AppHandle,
    window: WebviewWindow,
    titre: String,
    filtre: String,
    dossier: bool,
) -> Res<Option<ImportCatalogue>> {
    let destination = etat.chemins.panneaux.clone();
    bloquant(move || {
        let boite = app.dialog().file().set_parent(&window).set_title(titre);
        let inaccessible = |e: String| msg!("theme.erreur.fichier", erreur = e);
        let fichiers = if dossier {
            let Some(choix) = boite.blocking_pick_folder() else { return Ok(None) };
            let source = choix.into_path().map_err(|e| inaccessible(e.to_string()))?;
            let illisible = |e: std::io::Error| msg!("panneau.dossier_illisible", chemin = source.display().to_string(), erreur = e.to_string());
            let fichiers = panneau::fichiers_json(&source).map_err(illisible)?;
            if fichiers.is_empty() {
                return Err(msg!("panneau.dossier_illisible", chemin = source.display().to_string(), erreur = msg!("panneau.erreur.aucun_fichier")));
            }
            fichiers
        } else {
            let Some(choix) = boite.add_filter(filtre, &["json"]).blocking_pick_files() else { return Ok(None) };
            choix.into_iter().map(|c| c.into_path().map_err(|e| inaccessible(e.to_string()))).collect::<Res<Vec<_>>>()?
        };
        let (importes, refuses) = panneau::importer(&fichiers, &destination);
        Ok(Some(ImportCatalogue { importes, refuses }))
    })
    .await
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use flapflap_core::horloge::{DateHeure, HorlogeVirtuelle};
    use flapflap_core::service::{Config, EtatService, FabriqueSimulee, Sortie};
    use serde_json::json;

    struct Muet;

    impl Sortie for Muet {
        fn journal(&self, _: &Message, _: Niveau) {}
        fn etat(&self, _: &EtatService) {}
        fn alertes(&self, _: &[Message]) {}
        fn relu(&self, _: Option<&[Option<i32>]>) {}
        fn progression(&self, _: Option<u8>) {}
    }

    pub(crate) fn service() -> Service {
        let horloge = Arc::new(HorlogeVirtuelle::new());
        Service::demarrer(Config {
            fabrique: Arc::new(FabriqueSimulee::new(horloge.clone())),
            horloge,
            sortie: Arc::new(Muet),
            heure: Arc::new(|| DateHeure { annee: 2026, mois: 12, jour: 27, heure: 9, minute: 5, seconde: 7 }),
            chemin_protocole: std::env::temp_dir().join("Palinc.log"),
        })
    }

    fn choisi(id: &str, gare: &str, voie: &str, genre: &str) -> Value {
        json!({ "id": id, "gare": gare, "voie": voie, "type": genre })
    }

    fn dossier(nom: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("flapflap-panneaux-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Préférences écrites telles quelles, puis lues comme au démarrage.
    fn lire(prefs: &Value) -> Chargement {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let d = dossier(&format!("lire-{}", N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        let f = d.join("preferences.json");
        std::fs::write(&f, prefs.to_string()).unwrap();
        let lu = preferences::charger(&f, "h");
        let _ = std::fs::remove_dir_all(&d);
        lu
    }

    /// Démarrage : (identifiant, blocage, écritures dans les modules permises).
    fn demarrer(fichier: &Path, panneaux: &Path, simulateur: bool) -> (Service, Chargement, (String, Option<String>, bool)) {
        let lu = preferences::charger(fichier, "h");
        let s = service();
        reprendre(&s, panneaux, &lu, simulateur);
        let vue = vue_courante(&s);
        let etat = (vue.resume.id.clone(), vue.bloque.map(|m| m.cle), vue.ecritures);
        (s, lu, etat)
    }

    /// Quelle que soit la façon dont `preferences.json` est abîmé, tout reste
    /// bloqué, même après un enregistrement et un redémarrage, jusqu'à ce que
    /// l'utilisateur choisisse (Sierre compris).
    #[test]
    fn preferences_abimees_jamais_sierre() {
        let bon = json!({ "schema_version": 1, "panneau": {
            "choisi": choisi("aarau-p5v3", "Aarau", "4", "P5v(3)"), "choisi_simulateur": choisi("aarau-p5v3", "Aarau", "4", "P5v(3)") } })
        .to_string();
        let latin1: Vec<u8> = bon.replace("Aarau", "Zürich").chars().map(|c| c as u32 as u8).collect();
        let cas: [(&str, Vec<u8>); 10] = [
            ("coupé", bon.as_bytes()[..bon.len() - 5].to_vec()),
            ("vide", vec![]),
            ("zéros", vec![0; 200]),
            ("latin-1", latin1),
            ("UTF-16", bon.encode_utf16().flat_map(u16::to_le_bytes).collect()),
            ("liste", b"[]".to_vec()),
            ("schéma futur", bon.replace("\"schema_version\":1", "\"schema_version\":2").into_bytes()),
            ("section perdue", br#"{"schema_version":1,"panneau":3}"#.to_vec()),
            ("clé en double", br#"{"schema_version":1,"panneau":{},"panneau":{}}"#.to_vec()),
            ("choix invalide", br#"{"schema_version":1,"panneau":{"choisi":3,"choisi_simulateur":null}}"#.to_vec()),
        ];
        let d = dossier("abimees");
        let f = d.join("preferences.json");
        let bloque = ("sierre-voie-3".to_owned(), Some("panneau.introuvable".to_owned()), false);
        for (nom, octets) in cas {
            for simulateur in [false, true] {
                std::fs::write(&f, &octets).unwrap();
                let (_, lu, etat) = demarrer(&f, &d, simulateur);
                assert_eq!(etat, bloque, "{nom}, simulateur {simulateur}");
                assert!(!lu.messages.is_empty(), "{nom} : la raison est dite");
                // l'interface enregistre tout son état, Sierre par défaut compris
                let registre = Registre::new(f.clone(), &lu);
                let mut prefs = lu.preferences.clone();
                prefs["apparence"]["densite"] = json!("compacte");
                registre.enregistrer(&prefs, "h").unwrap();
                for s in [false, true] {
                    let (_, lu, etat) = demarrer(&f, &d, s);
                    assert_eq!(etat, bloque, "{nom} : second démarrage, simulateur {s}");
                    assert_eq!(lu.preferences["apparence"]["densite"], json!("compacte"), "{nom}");
                }
                // Sierre, choisi dans la liste
                let sierre = &panneau::lister(&[])[0];
                let choix = json!({ "id": sierre.id, "gare": sierre.gare, "voie": "3", "type": sierre.type_panneau, "textes": sierre.textes });
                choisir(&service(), &registre, &d, simulateur, &ChoixPanneau::deserialize(choix).unwrap()).unwrap();
                assert_eq!(demarrer(&f, &d, simulateur).2, ("sierre-voie-3".to_owned(), None, true), "{nom}");
                assert_eq!(demarrer(&f, &d, !simulateur).2, bloque, "{nom} : l'autre choix reste à faire");
            }
        }
        // illisible sans être abîmé (ici, un dossier porte son nom)
        std::fs::remove_file(&f).unwrap();
        std::fs::create_dir(&f).unwrap();
        assert_eq!(demarrer(&f, &d, false).2, bloque);
        // absent : première installation
        std::fs::remove_dir(&f).unwrap();
        assert_eq!(demarrer(&f, &d, false).2, ("sierre-voie-3".to_owned(), None, true));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Un tableau importé, choisi avec ses textes : fichier disparu ou refusé,
    /// tout est bloqué au lieu de passer à la ligne publique du même nom.
    #[test]
    fn fichier_importe_disparu() {
        let d = dossier("disparu");
        let (f, panneaux) = (d.join("preferences.json"), d.join("panneaux"));
        let fichier = panneaux.join("aarau-p5v3.json");
        let palette = json!({ "texte": "Montclair", "fond": "#2d327d", "couleur_texte": "#ffffff", "italique": false, "oeil": false });
        let modules: Vec<Value> = [("heure", 0, 0, 40), ("minute", 0, 162, 62), ("retard", 0, 388, 40), ("categorie", 0, 751, 40), ("via", 1, 0, 62), ("remarque", 1, 751, 62), ("destination", 2, 0, 62)]
            .iter()
            .enumerate()
            .map(|(rang, (cle, ligne, x, positions))| {
                json!({ "cle": cle, "fonction": cle, "ligne": ligne, "x_mm": x, "largeur_mm": 738, "positions": positions, "table": positions.to_string(),
                    "rang": rang, "neutre": positions - 1, "palettes": { "4": palette }, "obsoletes": [] })
            })
            .collect();
        let importe = json!({ "schema": 1, "id": "aarau-p5v3", "gare": "Aarau", "type": "P5v(3)", "voies": ["4"], "etat": "non_controle",
            "ordre_prouve": true, "bini": [], "modules": modules });
        std::fs::create_dir_all(&panneaux).unwrap();
        let mut choix = choisi("aarau-p5v3", "Aarau", "4", "P5v(3)");
        choix["textes"] = true.into();
        let registre = Registre::new(f.clone(), &preferences::charger(&f, "h"));
        let choisir = |choix: Value| choisir(&service(), &registre, &panneaux, false, &ChoixPanneau::deserialize(choix).unwrap());

        std::fs::write(&fichier, importe.to_string()).unwrap();
        assert!(choisir(choix).unwrap().bloque.is_none());
        let (s, _, etat) = demarrer(&f, &panneaux, false);
        assert_eq!(etat, ("aarau-p5v3".into(), None, false));
        assert!(s.panneau().textes_connus() && s.ordre_accepte());
        let bloque = ("sierre-voie-3".to_owned(), Some("panneau.introuvable".to_owned()), false);
        let mut sans_textes = importe.clone();
        for m in sans_textes["modules"].as_array_mut().unwrap() {
            m["palettes"] = json!({});
        }
        for contenu in ["{", &sans_textes.to_string()] {
            std::fs::write(&fichier, contenu).unwrap();
            assert_eq!(demarrer(&f, &panneaux, false).2, bloque);
        }
        std::fs::remove_file(&fichier).unwrap();
        assert_eq!(demarrer(&f, &panneaux, false).2, bloque);
        // choisi sans textes (ou par une version qui ne le disait pas) : la ligne
        // publique est bien celle qu'on a choisie
        for textes in [Some(false), None] {
            let mut choix = choisi("aarau-p5v3", "Aarau", "4", "P5v(3)");
            if let Some(t) = textes {
                choix["textes"] = t.into();
            }
            choisir(choix).unwrap();
            let (s, _, etat) = demarrer(&f, &panneaux, false);
            assert_eq!(etat, ("aarau-p5v3".into(), None, false));
            assert!(!s.ordre_accepte(), "sans textes : le nombre de palettes est supposé");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Le choix est sur le disque dès que la commande répond, et aucun état de
    /// l'interface ne le remplace (page rechargée, valeur qu'elle refuse).
    #[test]
    fn choix_enregistre_par_la_commande_seule() {
        let d = dossier("commande");
        let f = d.join("preferences.json");
        let aarau = ChoixPanneau::deserialize(choisi("aarau-p5v3", "Aarau", "4", "P5v(3)")).unwrap();
        for simulateur in [false, true] {
            let lu = preferences::charger(&f, "h");
            let registre = Registre::new(f.clone(), &lu);
            choisir(&service(), &registre, &d, simulateur, &aarau).unwrap();
            assert_eq!(demarrer(&f, &d, simulateur).2, ("aarau-p5v3".into(), None, false), "coupure juste après le choix");
            // état du lancement (Sierre), une préférence changée
            let mut prefs = lu.preferences.clone();
            prefs["apparence"]["densite"] = json!(if simulateur { "normale" } else { "compacte" });
            registre.enregistrer(&prefs, "h").unwrap();
            let (_, relu, etat) = demarrer(&f, &d, simulateur);
            assert_eq!(etat.0, "aarau-p5v3");
            assert_eq!(relu.preferences, registre.connues(), "ce que reçoit une page rechargée");
        }
        // refusé (tableau inconnu) : l'ancien choix reste
        let registre = Registre::new(f.clone(), &preferences::charger(&f, "h"));
        let inconnu = ChoixPanneau::deserialize(choisi("valbourg-1", "Valbourg", "1", "P5(3)")).unwrap();
        assert_eq!(choisir(&service(), &registre, &d, false, &inconnu).unwrap_err().cle, "panneau.introuvable");
        assert_eq!(demarrer(&f, &d, false).2 .0, "aarau-p5v3");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Fichier tenu par un autre programme (antivirus, sauvegarde) : le tableau
    /// ne change pas sans être enregistré, et le choix reste à refaire. Tenu un
    /// court moment, il est attendu.
    #[test]
    #[cfg(windows)]
    fn choix_impossible_a_enregistrer() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = dossier("tenu");
        let f = d.join("preferences.json");
        // sans FILE_SHARE_DELETE : lecture et écriture passent, le renommage non
        let tenir = || std::fs::File::options().read(true).share_mode(1 | 2).open(&f).unwrap();
        let aarau = ChoixPanneau::deserialize(choisi("aarau-p5v3", "Aarau", "4", "P5v(3)")).unwrap();
        for simulateur in [false, true] {
            std::fs::write(&f, r#"{"schema_version":1}"#).unwrap();
            let s = service();
            let (jeton, registre) = (s.jeton(), Registre::new(f.clone(), &preferences::charger(&f, "h")));
            let tenu = tenir();
            let refus = choisir(&s, &registre, &d, simulateur, &aarau).unwrap_err();
            assert_eq!(refus.cle, "panneau.choix_non_enregistre");
            assert!(refus.to_string().contains("preferences.json"), "{refus}");
            assert_eq!((s.panneau().id.as_str(), s.jeton()), ("sierre-voie-3", jeton), "le tableau et le suivi continuent");
            drop(tenu);
            assert_eq!(demarrer(&f, &d, simulateur).2 .0, s.panneau().id, "le lancement suivant montre le même tableau");
            // un nouvel essai, le fichier relâché peu après
            let tenu = tenir();
            let relacher = std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(300));
                drop(tenu);
            });
            assert_eq!(choisir(&s, &registre, &d, simulateur, &aarau).unwrap().resume.id, "aarau-p5v3");
            relacher.join().unwrap();
            assert_eq!(demarrer(&f, &d, simulateur).2 .0, "aarau-p5v3");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Le tableau enregistré est repris ; absent ou invalide, tout est refusé
    /// au lieu de revenir à Sierre.
    #[test]
    fn choix_repris_au_demarrage() {
        let absent = std::env::temp_dir().join(format!("flapflap-sans-panneaux-{}", std::process::id()));
        let essai = |prefs: Value, simulateur: bool| {
            let s = service();
            let raisons = reprendre(&s, &absent, &lire(&prefs), simulateur);
            let cles: Vec<String> = raisons.into_iter().map(|m| m.cle).collect();
            (s.panneau().id.clone(), s.blocage().map(|m| m.to_string()), cles, s.ordre_accepte())
        };
        // première installation, ou préférences de la 0.7.0
        assert_eq!(essai(json!({}), false), ("sierre-voie-3".into(), None, vec![], true));
        let aarau = choisi("aarau-p5v3", "Aarau", "4", "P5v(3)");
        // ordre prouvé mais aucun texte : le nombre de palettes reste à accepter
        assert_eq!(essai(json!({ "panneau": { "choisi": aarau } }), false), ("aarau-p5v3".into(), None, vec![], false));
        // le simulateur a son propre choix
        assert_eq!(essai(json!({ "panneau": { "choisi": aarau } }), true).0, "sierre-voie-3");
        assert_eq!(essai(json!({ "panneau": { "choisi_simulateur": aarau } }), true).0, "aarau-p5v3");

        let disparu = choisi("valbourg-1", "Valbourg", "1", "P5(3)");
        let (_, blocage, raisons, _) = essai(json!({ "panneau": { "choisi": disparu } }), false);
        assert!(blocage.unwrap().contains("valbourg-1"));
        assert_eq!(raisons, ["panneau.introuvable"]);
        let (_, blocage, raisons, _) = essai(json!({ "panneau": { "choisi": { "id": "../x" } } }), false);
        assert!(blocage.is_some() && raisons.is_empty());
        // un choix invalide du simulateur ne bloque pas le vrai tableau
        assert_eq!(essai(json!({ "panneau": { "choisi_simulateur": 3 } }), false).1, None);

        // palettes changées à la main : appliquées au tableau repris ; une valeur
        // abîmée ne bloque rien
        let perso = json!({ "sierre-voie-3": { "via2": { "3": true } }, "aarau-p5v3": { "autre1": { "2": true }, "via9": { "1": true } } });
        let lus = |prefs: Value| {
            let lu = lire(&prefs);
            let s = service();
            let raisons = reprendre(&s, &absent, &lu, false);
            let vue = vue_courante(&s);
            (serde_json::to_value(vue.obsoletes_perso).unwrap(), raisons.len(), lu.messages.len(), vue.raison_bini.map(|m| m.cle))
        };
        let grise = Some("affichage.bini_obsolete".to_owned());
        assert_eq!(lus(json!({ "panneau": { "obsoletes_perso": perso } })), (json!({ "via2": { "3": true } }), 0, 0, grise));
        let (choix, raisons, refus, _) = lus(json!({ "panneau": { "obsoletes_perso": perso, "choisi": aarau } }));
        assert_eq!((choix, raisons, refus), (json!({ "autre1": { "2": true } }), 1, 0), "module inconnu : ignoré et signalé");
        assert_eq!(lus(json!({ "panneau": { "obsoletes_perso": { "sierre-voie-3": { "via2": { "3": "oui" } } } } })), (json!({}), 0, 1, None));

        // disposition supposée : acceptée une fois pour toutes, par sa clé
        for (choix, genre) in [(choisi("baden-p4v2", "Baden", "2", "P4v(2)"), "P4v(2)"), (aarau, "P5v(3)")] {
            assert!(!essai(json!({ "panneau": { "choisi": choix } }), false).3);
            let gare = choix["gare"].as_str().unwrap();
            let cle = Panneau::generique(genre, gare, None).unwrap().cle_ordre();
            assert!(essai(json!({ "panneau": { "choisi": choix, "ordres_confirmes": [cle] } }), false).3);
            let autre = format!("{}-0123456789abcdef", choix["id"].as_str().unwrap());
            assert!(!essai(json!({ "panneau": { "choisi": choix, "ordres_confirmes": [autre] } }), false).3);
        }
    }

    #[test]
    fn titre_de_la_fenetre() {
        let sierre = Panneau::sierre();
        let aarau = |voie| Panneau::generique("P5v(3)", "Aarau", voie).unwrap();
        assert_eq!(titre_du_tableau(sierre, false).rendre("fr"), msg!("fenetre.titre").rendre("fr"));
        assert_eq!(titre_du_tableau(sierre, true).rendre("de"), msg!("fenetre.titre_simulateur").rendre("de"));
        for simulateur in [false, true] {
            for langue in ["fr", "de", "it", "en"] {
                let titre = |voie| titre_du_tableau(&aarau(voie), simulateur).rendre(langue);
                let (avec, sans) = (titre(Some("4")), titre(None));
                assert!(avec.contains("Aarau") && avec.contains('4') && !avec.contains("Sierre"), "{avec}");
                assert!(sans.contains("Aarau") && !sans.contains('4') && !sans.contains('{'), "{sans}");
            }
        }
        // tableau introuvable : jamais le nom de Sierre
        let s = service();
        assert!(titre(&s, false).rendre("fr").contains("Sierre"));
        s.bloquer(msg!("panneau.introuvable", id = "x"));
        for simulateur in [false, true] {
            let sans = titre(&s, simulateur).rendre("fr");
            assert!(!sans.contains("Sierre") && sans.contains("SIMULATEUR") == simulateur, "{sans}");
        }
    }
}
