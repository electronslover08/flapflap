//! Commandes du tableau courant : liste, choix, aperçu, ordre des modules,
//! import d'un catalogue. Les tableaux importés sont dans
//! `%APPDATA%\FlapFlap\panneaux\` ; ils ne quittent jamais ce PC.

use flapflap_core::message::{Message, Param};
use flapflap_core::msg;
use flapflap_core::panneau::{self, ChoixPanneau, ObsoletesPerso, Panneau, PanneauVue, ResumePanneau, SIERRE};
use flapflap_core::preferences;
use flapflap_core::service::Service;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use tauri::{AppHandle, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::commandes::{bloquant, Etat, Res};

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

/// Au démarrage : reprend le tableau enregistré. S'il est introuvable ou
/// invalide, le service refuse toute opération jusqu'à un nouveau choix ; les
/// raisons sont rendues. `refus` : messages de la lecture des préférences.
pub fn reprendre(service: &Service, dossier: &Path, prefs: &Value, refus: &[Message], simulateur: bool) -> Vec<Message> {
    let confirmes = preferences::obtenir(prefs, "panneau.ordres_confirmes").and_then(Value::as_array);
    service.ordres_confirmes(confirmes.into_iter().flatten().filter_map(Value::as_str).map(str::to_owned));
    // clé invalide : aucun choix, et la raison est dans les erreurs des préférences
    let obsoletes = preferences::obtenir(prefs, "panneau.obsoletes_perso").map(BTreeMap::<String, ObsoletesPerso>::deserialize);
    let mut raisons = reprendre_choix(service, dossier, prefs, refus, simulateur);
    match obsoletes {
        Some(Ok(choix)) => raisons.extend(service.obsoletes_enregistrees(choix)),
        Some(Err(e)) => raisons.push(msg!("brut", texte = e.to_string())),
        None => {}
    }
    raisons
}

fn reprendre_choix(service: &Service, dossier: &Path, prefs: &Value, refus: &[Message], simulateur: bool) -> Vec<Message> {
    let cle = cle_choix(simulateur);
    // valeur enregistrée invalide : son défaut serait Sierre, sans que
    // l'utilisateur l'ait choisi
    let invalide = refus.iter().any(|m| m.cle == "preferences.invalide" && m.params.get("cle") == Some(&Param::from(cle)));
    let choix = preferences::obtenir(prefs, cle).filter(|_| !invalide).map(ChoixPanneau::deserialize);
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
pub fn titre(panneau: &Panneau, simulateur: bool) -> Message {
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

/// Change de tableau (refusé si connecté). L'interface enregistre ensuite le
/// choix dans les préférences.
#[tauri::command]
pub async fn choisir_panneau(etat: State<'_, Etat>, window: WebviewWindow, choix: ChoixPanneau) -> Res<PanneauVue> {
    let dossier = etat.chemins.panneaux.clone();
    let service = Arc::clone(&etat.service);
    let vue = bloquant(move || {
        service.choisir_panneau(panneau::charger(&dossier, &choix)?)?;
        Ok(vue_courante(&service))
    })
    .await?;
    let _ = window.set_title(&titre(&etat.service.panneau(), etat.demarrage.simulateur).rendre(etat.langue.actuelle()));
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

/// L'utilisateur accepte l'ordre supposé du tableau courant (l'interface
/// ajoute l'identifiant à `panneau.ordres_confirmes`).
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
mod tests {
    use super::*;
    use flapflap_core::horloge::{DateHeure, HorlogeVirtuelle};
    use flapflap_core::service::{Config, EtatService, FabriqueSimulee, Sortie};
    use flapflap_core::Niveau;
    use serde_json::json;

    struct Muet;

    impl Sortie for Muet {
        fn journal(&self, _: &Message, _: Niveau) {}
        fn etat(&self, _: &EtatService) {}
        fn alertes(&self, _: &[Message]) {}
        fn relu(&self, _: Option<&[Option<i32>]>) {}
        fn progression(&self, _: Option<u8>) {}
    }

    fn service() -> Service {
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

    /// Le tableau enregistré est repris ; absent ou invalide, tout est refusé
    /// au lieu de revenir à Sierre.
    #[test]
    fn choix_repris_au_demarrage() {
        let absent = std::env::temp_dir().join(format!("flapflap-sans-panneaux-{}", std::process::id()));
        let essai = |prefs: Value, simulateur: bool| {
            let (valides, refus) = preferences::valider(&prefs);
            let s = service();
            let raisons = reprendre(&s, &absent, &valides, &refus, simulateur);
            let cles: Vec<String> = raisons.into_iter().map(|m| m.cle).collect();
            (s.panneau().id.clone(), s.blocage().map(|m| m.to_string()), cles, s.ordre_accepte())
        };
        // première installation, ou préférences de la 0.7.0
        assert_eq!(essai(json!({}), false), ("sierre-voie-3".into(), None, vec![], true));
        let aarau = choisi("aarau-p5v3", "Aarau", "4", "P5v(3)");
        assert_eq!(essai(json!({ "panneau": { "choisi": aarau } }), false), ("aarau-p5v3".into(), None, vec![], true));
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
            let (valides, refus) = preferences::valider(&prefs);
            let s = service();
            let raisons = reprendre(&s, &absent, &valides, &refus, false);
            let vue = vue_courante(&s);
            (serde_json::to_value(vue.obsoletes_perso).unwrap(), raisons.len(), refus.len(), vue.raison_bini.map(|m| m.cle))
        };
        let grise = Some("affichage.bini_obsolete".to_owned());
        assert_eq!(lus(json!({ "panneau": { "obsoletes_perso": perso } })), (json!({ "via2": { "3": true } }), 0, 0, grise));
        let (choix, raisons, refus, _) = lus(json!({ "panneau": { "obsoletes_perso": perso, "choisi": aarau } }));
        assert_eq!((choix, raisons, refus), (json!({ "autre1": { "2": true } }), 1, 0), "module inconnu : ignoré et signalé");
        assert_eq!(lus(json!({ "panneau": { "obsoletes_perso": { "sierre-voie-3": { "via2": { "3": "oui" } } } } })), (json!({}), 0, 1, None));

        // ordre supposé : confirmé une fois pour toutes
        let olten = choisi("baden-p4v2", "Baden", "2", "P4v(2)");
        assert!(!essai(json!({ "panneau": { "choisi": olten } }), false).3);
        assert!(essai(json!({ "panneau": { "choisi": olten, "ordres_confirmes": ["baden-p4v2"] } }), false).3);
    }

    #[test]
    fn titre_de_la_fenetre() {
        let sierre = Panneau::sierre();
        let aarau = |voie| Panneau::generique("P5v(3)", "Aarau", voie).unwrap();
        assert_eq!(titre(sierre, false).rendre("fr"), msg!("fenetre.titre").rendre("fr"));
        assert_eq!(titre(sierre, true).rendre("de"), msg!("fenetre.titre_simulateur").rendre("de"));
        for simulateur in [false, true] {
            for langue in ["fr", "de", "it", "en"] {
                let (avec, sans) = (titre(&aarau(Some("4")), simulateur).rendre(langue), titre(&aarau(None), simulateur).rendre(langue));
                assert!(avec.contains("Aarau") && avec.contains('4') && !avec.contains("Sierre"), "{avec}");
                assert!(sans.contains("Aarau") && !sans.contains('4') && !sans.contains('{'), "{sans}");
            }
        }
    }
}
