// Pas de console en version finale : l'application est lancée par double-clic.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod chemins;
mod commandes;
mod fenetre;
mod gare;
mod maj;
mod panneaux;
mod sortie;

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use flapflap_core::horloge::{Horloge, HorlogeReelle};
use flapflap_core::message;
use flapflap_core::preferences;
use flapflap_core::reglages::charger_reglages;
use flapflap_core::service::{Config, Fabrique, FabriqueReelle, FabriqueSimulee, Service};
use tauri::{Emitter, Manager, WebviewWindow, WindowEvent};

use chemins::Chemins;
use commandes::{Demarrage, Etat};
use sortie::SortieTauri;

/// Si l'interface ne s'est pas signalée (erreur de chargement), la fenêtre est
/// montrée quand même après ce délai : jamais de processus invisible.
const AFFICHAGE_DE_SECOURS: Duration = Duration::from_secs(3);
/// Fermeture : l'interface enregistre puis appelle `quitter` ; sinon, sortie
/// forcée après ce délai.
const FERMETURE_DE_SECOURS: Duration = Duration::from_secs(3);
/// Taille de la fenêtre au démarrage (zone client) ; minimum : tauri.conf.json.
const LARGEUR: f64 = 1280.0;
const HAUTEUR: f64 = 800.0;

#[derive(Default)]
struct Arguments {
    /// Matériel simulé (tableau et bus des modules), réglages à part.
    simulateur: bool,
    /// Fichier de réglages imposé (captures d'écran).
    reglages: Option<PathBuf>,
    /// Scénario de capture d'écran.
    capture: Option<String>,
}

fn lire_arguments(args: impl Iterator<Item = String>) -> Arguments {
    let mut a = Arguments::default();
    let mut args = args.peekable();
    while let Some(x) = args.next() {
        match x.as_str() {
            "--simulateur" => a.simulateur = true,
            "--reglages" => a.reglages = args.next().map(PathBuf::from),
            "--capture" => a.capture = args.next(),
            _ => {}
        }
    }
    a
}

/// Une panique est consignée dans crash.txt avant la sortie : un incident est
/// ainsi diagnostiquable même lancé par double-clic, sans console.
fn installer_journal_de_plantage(chemin: PathBuf) {
    let defaut = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let quand = sortie::heure_locale();
        let fil = std::thread::current().name().unwrap_or("?").to_owned();
        if let Some(d) = chemin.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&chemin) {
            let _ = writeln!(
                f,
                "[{} {}] version {} fil {fil} : {info}\n{}\n",
                quand.date_courte(),
                quand.heure_texte(),
                env!("CARGO_PKG_VERSION"),
                std::backtrace::Backtrace::force_capture()
            );
        }
        defaut(info);
    }));
}

/// Fenêtre de 1280 x 800 si l'écran le permet, sinon agrandie (1366 x 768 :
/// la zone de travail n'a que ~720 px de haut avec la barre des tâches).
/// Position et taille enregistrées à la fermeture (préférence
/// `disposition.fenetre`) : restaurées seulement si la barre de titre reste
/// sur un écran actuel ; true si restaurées.
fn restaurer_geometrie(window: &WebviewWindow, g: &fenetre::Geometrie) -> bool {
    let zones: Vec<fenetre::Zone> = window
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| {
            let z = m.work_area();
            fenetre::Zone { x: z.position.x, y: z.position.y, largeur: z.size.width, hauteur: z.size.height }
        })
        .collect();
    let s = window.scale_factor().unwrap_or(1.0);
    // minimum de tauri.conf.json (zone client 1100 × 668)
    let minimum = ((1100.0 * s) as u32, (668.0 * s) as u32);
    let Some(g) = fenetre::geometrie_acceptee(g, &zones, minimum) else { return false };
    let _ = window.set_position(tauri::PhysicalPosition::new(g.x, g.y));
    let _ = window.set_size(tauri::PhysicalSize::new(g.largeur, g.hauteur));
    if g.agrandie {
        let _ = window.maximize();
    }
    true
}

fn ajuster_taille(window: &WebviewWindow) {
    if let Ok(Some(ecran)) = window.current_monitor() {
        let s = ecran.scale_factor();
        let zone = ecran.work_area();
        let (l, h) = (zone.size.width as f64 / s, zone.size.height as f64 / s);
        if l < LARGEUR + 16.0 || h < HAUTEUR + 40.0 {
            let _ = window.maximize();
        }
    }
}

fn main() {
    let args = lire_arguments(std::env::args().skip(1));
    let chemins = Chemins::new(args.simulateur, args.reglages.clone());
    installer_journal_de_plantage(chemins.crash.clone());
    let (reglages, erreurs_reglages) = charger_reglages(&chemins.reglages);
    let maintenant = sortie::heure_locale();
    let horodatage = format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        maintenant.annee, maintenant.mois, maintenant.jour, maintenant.heure, maintenant.minute, maintenant.seconde
    );
    let prefs = preferences::charger(&chemins.preferences, &horodatage);

    let horloge: Arc<dyn Horloge> = Arc::new(HorlogeReelle::new());
    let simule = args.simulateur.then(|| Arc::new(FabriqueSimulee::new(Arc::clone(&horloge))));
    let fabrique: Arc<dyn Fabrique> = match &simule {
        Some(f) => f.clone(),
        None => Arc::new(FabriqueReelle),
    };
    let sortie = Arc::new(SortieTauri::default());
    let service = Arc::new(Service::demarrer(Config {
        fabrique,
        horloge,
        sortie: sortie.clone(),
        heure: Arc::new(sortie::heure_locale),
        chemin_protocole: chemins.protocole.clone(),
    }));
    let erreurs_panneaux =
        panneaux::reprendre(&service, &chemins.panneaux, &prefs.preferences, &prefs.messages, args.simulateur);
    let theme = reglages.theme.clone();
    let langues_systeme = fenetre::langues_systeme();
    let langue = message::resoudre_langue(
        preferences::obtenir(&prefs.preferences, "general.langue").and_then(serde_json::Value::as_str).unwrap_or("systeme"),
        &langues_systeme,
    );
    let demarrage = Demarrage {
        reglages,
        erreurs_reglages,
        preferences: prefs.preferences.clone(),
        erreurs_preferences: prefs.messages,
        chemin_preferences: chemins.preferences.display().to_string(),
        accent_systeme: fenetre::accent_systeme(),
        langues_systeme,
        build: commandes::InfoBuild::actuel(),
        windows: fenetre::version_windows(),
        webview: tauri::webview_version().unwrap_or_default(),
        chemin_reglages: chemins.reglages.display().to_string(),
        chemin_protocole: chemins.protocole.display().to_string(),
        version: env!("CARGO_PKG_VERSION").into(),
        simulateur: args.simulateur,
        capture: args.capture.clone(),
        panneau: panneaux::vue_courante(&service),
        erreurs_panneaux,
        chemin_panneaux: chemins.panneaux.display().to_string(),
    };
    let titre = panneaux::titre(&service.panneau(), args.simulateur);
    // géométrie enregistrée : jamais en capture (le script place la fenêtre)
    let geometrie = preferences::obtenir(&prefs.preferences, "disposition.fenetre")
        .filter(|_| args.capture.is_none())
        .and_then(|v| serde_json::from_value::<fenetre::Geometrie>(v.clone()).ok());
    let preferences_demarrage = prefs.preferences;
    let fermeture = Arc::new(AtomicBool::new(false));
    // « Comme en gare » : aucune requête avant un clic ; en capture, jamais de réseau
    let (source, maintenant): (Box<dyn gare::Source>, Box<dyn Fn() -> i64 + Send>) = match &args.capture {
        Some(scenario) => {
            let e = gare::Enregistrement::pour(scenario);
            (Box::new(e.clone()), Box::new(move || e.maintenant()))
        }
        None => (Box::new(gare::Horaire::default()), Box::new(gare::maintenant)),
    };
    let evenements = Arc::clone(&sortie);
    let suivi = Arc::new(gare::Gare::lancer(gare::Config {
        service: Arc::clone(&service),
        source,
        maintenant,
        sortie: sortie.clone(),
        publier: Box::new(move |etat| evenements.emettre("gare", etat.clone())),
    }));
    let suivi_ferme = Arc::clone(&suivi);

    let mut constructeur = tauri::Builder::default();
    // Instance unique pour le vrai matériel (deux instances se disputeraient
    // le port série) : la seconde passe la main à la première, mise au premier
    // plan. Jamais avec --simulateur ni --capture (essais et captures lancent
    // leurs propres instances). Greffon enregistré en premier (documentation).
    if !args.simulateur && args.capture.is_none() {
        constructeur = constructeur.plugin(tauri_plugin_single_instance::init(|app, _args, _dossier| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }));
    }
    constructeur
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(Etat { service, chemins, demarrage, simule, langue: panneaux::Langue::new(langue) })
        .manage(maj::EtatMaj::default())
        .manage(suivi)
        .setup(move |app| {
            sortie.attacher(app.handle().clone());
            if let Some(window) = app.get_webview_window("main") {
                // mode puis fond du jeu actif, avant l'affichage : aucun flash ;
                // l'interface applique ensuite toutes ses couleurs et la barre de titre
                let mode = commandes::appliquer_mode(&window, &theme);
                let jeu = commandes::jeu_au_demarrage(&preferences_demarrage, mode);
                if let Some(fond) = jeu.couleurs.get("fond") {
                    commandes::appliquer_fond(&window, fond);
                }
                fenetre::surveiller_accent(app.handle().clone());
                if !geometrie.is_some_and(|g| restaurer_geometrie(&window, &g)) {
                    ajuster_taille(&window);
                }
                // titre dans la langue choisie, avant l'affichage ; ensuite : `definir_langue`
                let _ = window.set_title(&titre.rendre(langue));
                std::thread::spawn(move || {
                    std::thread::sleep(AFFICHAGE_DE_SECOURS);
                    let _ = window.show();
                });
            }
            Ok(())
        })
        .on_window_event(move |window, event| {
            // La croix : l'interface enregistre les réglages, puis appelle `quitter`.
            if let WindowEvent::CloseRequested { api, .. } = event {
                if !fermeture.swap(true, Ordering::AcqRel) {
                    suivi_ferme.fermer();
                    api.prevent_close();
                    let _ = window.emit("fermeture", ());
                    let app = window.app_handle().clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(FERMETURE_DE_SECOURS);
                        app.exit(0);
                    });
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commandes::demarrage,
            commandes::ui_prete,
            commandes::lister_ports,
            commandes::etat_service,
            commandes::parametres,
            commandes::detail_octets,
            commandes::composer,
            commandes::connecter,
            commandes::deconnecter,
            commandes::afficher,
            commandes::effacer,
            commandes::bini,
            commandes::lire_etat,
            commandes::reinitialiser,
            commandes::chercher_tableau,
            commandes::arreter_recherche,
            commandes::chercher_modules,
            commandes::palinc,
            commandes::enregistrer_reglages,
            commandes::choisir_theme,
            commandes::appliquer_fenetre,
            commandes::accent_systeme,
            commandes::enregistrer_preferences,
            commandes::exporter_jeu,
            commandes::importer_jeu,
            commandes::exporter_parametres,
            commandes::importer_parametres,
            commandes::ouvrir_dossier_palinc,
            commandes::simulateur,
            commandes::definir_langue,
            commandes::geometrie_fenetre,
            commandes::exporter_diagnostic,
            commandes::temoin_capture,
            commandes::quitter,
            commandes::relancer,
            panneaux::lister_panneaux,
            panneaux::panneau_courant,
            panneaux::choisir_panneau,
            panneaux::apercu_panneau,
            panneaux::confirmer_ordre,
            panneaux::definir_obsolete,
            panneaux::retablir_obsoletes,
            panneaux::importer_catalogue,
            gare::gare_demarrer,
            gare::gare_regler,
            gare::gare_arreter,
            gare::gare_etat,
            maj::maj_chercher,
            maj::maj_telecharger,
            maj::maj_installer,
        ])
        .run(tauri::generate_context!())
        .expect("impossible de démarrer l'interface");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments() {
        let a = lire_arguments(["--simulateur", "--reglages", "x.json", "--capture", "modules"].map(String::from).into_iter());
        assert!(a.simulateur);
        assert_eq!(a.reglages, Some(PathBuf::from("x.json")));
        assert_eq!(a.capture.as_deref(), Some("modules"));
        let b = lire_arguments(std::iter::empty());
        assert!(!b.simulateur && b.reglages.is_none() && b.capture.is_none());
    }

    #[test]
    fn arguments_de_relance() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let r = commandes::arguments_relance;
        assert_eq!(r(s(&[]), true), s(&["--simulateur"]));
        assert_eq!(r(s(&["--simulateur"]), false), s(&[]));
        assert_eq!(r(s(&["--simulateur", "--reglages", "x.json"]), false), s(&["--reglages", "x.json"]));
        assert_eq!(r(s(&["--reglages", "x.json", "--capture", "accueil"]), true), s(&["--reglages", "x.json", "--simulateur"]));
        // relu par lire_arguments : même mode demandé, réglages gardés
        let a = lire_arguments(r(s(&["--reglages", "x.json"]), true).into_iter());
        assert!(a.simulateur && a.capture.is_none());
        assert_eq!(a.reglages, Some(PathBuf::from("x.json")));
    }

    #[test]
    fn chemins() {
        let c = Chemins::new(false, None);
        assert!(c.reglages.ends_with("FlapFlap/reglages.json") || c.reglages.ends_with(r"FlapFlap\reglages.json"));
        assert!(c.protocole.ends_with("Palinc.log"));
        assert!(c.preferences.ends_with("preferences.json"));
        let s = Chemins::new(true, None);
        assert!(s.reglages.ends_with("reglages-simulateur.json"));
        assert!(s.protocole.ends_with("Palinc-simulateur.log"));
        assert_eq!(c.dossier, s.dossier);
        // --reglages : Palinc.log et crash.txt suivent le dossier imposé (captures isolées)
        let r = Chemins::new(true, Some(PathBuf::from("capt").join("reglages.json")));
        assert_eq!(r.dossier, PathBuf::from("capt"));
        assert_eq!(r.protocole, PathBuf::from("capt").join("Palinc-simulateur.log"));
        assert_eq!(r.crash, PathBuf::from("capt").join("crash.txt"));
        assert_eq!(r.panneaux, PathBuf::from("capt").join("panneaux"), "une capture ne lit pas les tableaux importés");
    }
}
