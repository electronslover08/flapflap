//! Commandes appelées par l'interface.
//!
//! Fines : elles transmettent au fil série (`Service`) et rendent son
//! résultat. Les opérations série, bloquantes, passent par `spawn_blocking`.
//! Une erreur est un message (clé de fr.json + paramètres) que l'interface
//! traduit ; celle d'une opération série est déjà écrite au journal.

use flapflap_core::apparence::{self, est_hex, rvb, Jeu, Mode};
use flapflap_core::diagnostic::{masquer_textes, rapport, textes_prives, Diagnostic};
use flapflap_core::cotapi::{code_palette, position_depuis_code};
use flapflap_core::message::{depuis_io, Message};
use flapflap_core::msg;
use flapflap_core::palinc::{Action, Assistant, Champs, LigneModule, Maj};
use flapflap_core::port::InfoPort;
use flapflap_core::preferences::{self, Registre};
use flapflap_core::reglages::{ecrire_reglages, Reglages};
use flapflap_core::service::{self, EtatService, FabriqueSimulee, Operation, Parametres, ParametresConnexion, Resultat, Service};
use flapflap_core::panneau::{self, PanneauVue};
use serde::Serialize;
use serde_json::Value;
use std::sync::{Arc, Mutex, PoisonError};
use tauri::window::Color;
use tauri::{AppHandle, State, Theme, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::chemins::Chemins;
use crate::fenetre::{self, AccentSysteme, BarreTitre};
use crate::panneaux::{titre, vue_courante, Langue};

pub type Res<T> = Result<T, Message>;

/// Taille maximale d'un fichier de jeu importé (un jeu complet fait ~2 Ko).
const IMPORT_MAX: u64 = 256 * 1024;

/// Informations de démarrage (réglages et préférences déjà validés).
#[derive(Clone, Serialize)]
pub struct Demarrage {
    pub reglages: Reglages,
    /// Valeurs invalides ou fichier corrompu : à écrire au journal.
    pub erreurs_reglages: Vec<Message>,
    /// Préférences complètes (schéma app/preferences/schema.json).
    pub preferences: Value,
    pub erreurs_preferences: Vec<Message>,
    pub chemin_preferences: String,
    /// Accent de Windows au démarrage (ensuite : événement `accent`).
    pub accent_systeme: Option<AccentSysteme>,
    /// Langues d'affichage préférées de Windows (« fr-CH »…), pour la
    /// préférence « langue du système ».
    pub langues_systeme: Vec<String>,
    /// « À propos » et diagnostic : commit, Windows, WebView2.
    pub build: InfoBuild,
    pub windows: String,
    pub webview: String,
    pub chemin_reglages: String,
    pub chemin_protocole: String,
    pub version: String,
    pub simulateur: bool,
    /// Scénario de capture d'écran (`--capture`), avec `--simulateur`.
    pub capture: Option<String>,
    /// Tableau choisi, repris des préférences.
    pub panneau: PanneauVue,
    /// Pourquoi le tableau enregistré n'a pas pu être repris : au journal.
    pub erreurs_panneaux: Vec<Message>,
    pub chemin_panneaux: String,
}

/// Build (build.rs) : empreinte et date du commit, arbre modifié.
#[derive(Clone, Serialize)]
pub struct InfoBuild {
    pub empreinte: String,
    pub date: String,
    pub modifie: bool,
}

impl InfoBuild {
    pub fn actuel() -> Self {
        InfoBuild {
            empreinte: env!("FLAPFLAP_GIT").into(),
            date: env!("FLAPFLAP_GIT_DATE").into(),
            modifie: env!("FLAPFLAP_GIT_MODIFIE") == "true",
        }
    }

    /// « abc1234 du 2026-11-17 (modifié) », pour le diagnostic.
    pub fn texte(&self) -> String {
        if self.empreinte.is_empty() {
            return "inconnu".into();
        }
        format!("{} du {}{}", self.empreinte, self.date, if self.modifie { " (modifié)" } else { "" })
    }
}

pub struct Etat {
    pub service: Arc<Service>,
    pub chemins: Chemins,
    pub demarrage: Demarrage,
    /// Matériel simulé (`--simulateur`) : pannes provoquées pour les captures.
    pub simule: Option<Arc<FabriqueSimulee>>,
    pub langue: Langue,
    pub registre: Arc<Registre>,
    /// Derniers réglages reçus de l'interface.
    pub reglages: Mutex<Reglages>,
}

impl Etat {
    /// Page rechargée : le tableau, les préférences et les réglages
    /// d'aujourd'hui, pas ceux du lancement (Sierre, peut-être, alors qu'un
    /// autre tableau est choisi).
    fn demarrage_actuel(&self) -> Demarrage {
        Demarrage {
            panneau: vue_courante(&self.service),
            preferences: self.registre.connues(),
            reglages: self.reglages.lock().unwrap_or_else(PoisonError::into_inner).clone(),
            ..self.demarrage.clone()
        }
    }

    fn retenir_reglages(&self, reglages: &Reglages) {
        *self.reglages.lock().unwrap_or_else(PoisonError::into_inner) = reglages.clone();
    }
}

pub async fn bloquant<T: Send + 'static>(f: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| msg!("brut", texte = e.to_string()))?
}

async fn operation(etat: &State<'_, Etat>, op: Operation) -> Res<Resultat> {
    let service = Arc::clone(&etat.service);
    bloquant(move || service.executer(op)).await
}

#[tauri::command]
pub fn demarrage(etat: State<'_, Etat>) -> Demarrage {
    etat.demarrage_actuel()
}

/// L'interface est dessinée : la fenêtre apparaît (pas de flash blanc).
#[tauri::command]
pub fn ui_prete(window: WebviewWindow) {
    let _ = window.show();
    let _ = window.set_focus();
}

#[tauri::command]
pub async fn lister_ports(etat: State<'_, Etat>) -> Res<Vec<InfoPort>> {
    let service = Arc::clone(&etat.service);
    bloquant(move || service.lister_ports().map_err(|e| msg!("brut", texte = e))).await
}

#[tauri::command]
pub fn etat_service(etat: State<'_, Etat>) -> EtatService {
    etat.service.etat()
}

#[tauri::command]
pub fn parametres(etat: State<'_, Etat>, parametres: Parametres) {
    etat.service.parametres(parametres);
}

#[tauri::command]
pub fn detail_octets(etat: State<'_, Etat>, actif: bool) {
    etat.service.detail_octets(actif);
}

#[derive(Serialize)]
pub struct Trame {
    lisible: String,
    hexa: String,
}

/// Trame d'une composition du tableau courant (aperçu « Trame » / « Hexa ») : la
/// logique reste en Rust.
#[tauri::command]
pub fn composer(etat: State<'_, Etat>, positions: Vec<i32>, adresse: u8) -> Res<Trame> {
    service::composer_pour(&etat.service.panneau(), &positions, adresse).map(|(lisible, hexa)| Trame { lisible, hexa })
}

#[tauri::command]
pub async fn connecter(etat: State<'_, Etat>, connexion: ParametresConnexion) -> Res<()> {
    operation(&etat, Operation::Connecter(connexion)).await.map(|_| ())
}

#[tauri::command]
pub async fn deconnecter(etat: State<'_, Etat>) -> Res<()> {
    operation(&etat, Operation::Deconnecter).await.map(|_| ())
}

#[tauri::command]
pub async fn afficher(etat: State<'_, Etat>, positions: Vec<i32>, verifier: bool, delai: u32) -> Res<()> {
    operation(&etat, Operation::Afficher { positions, verifier, delai }).await.map(|_| ())
}

#[tauri::command]
pub async fn effacer(etat: State<'_, Etat>) -> Res<()> {
    operation(&etat, Operation::Effacer).await.map(|_| ())
}

/// « Ne montez pas », envoyé aussitôt : les palettes viennent du tableau choisi.
#[tauri::command]
pub async fn bini(etat: State<'_, Etat>) -> Res<()> {
    operation(&etat, Operation::Bini).await.map(|_| ())
}

#[tauri::command]
pub async fn lire_etat(etat: State<'_, Etat>) -> Res<()> {
    operation(&etat, Operation::LireEtat).await.map(|_| ())
}

#[tauri::command]
pub async fn reinitialiser(etat: State<'_, Etat>) -> Res<()> {
    operation(&etat, Operation::Reinitialiser).await.map(|_| ())
}

/// Recherche de l'adresse du tableau : première adresse qui répond.
#[tauri::command]
pub async fn chercher_tableau(etat: State<'_, Etat>) -> Res<Option<u8>> {
    match operation(&etat, Operation::ChercherTableau).await? {
        Resultat::Adresse(a) => Ok(a),
        r => Err(msg!("commande.resultat_inattendu", resultat = format!("{r:?}"))),
    }
}

#[tauri::command]
pub fn arreter_recherche(etat: State<'_, Etat>) {
    etat.service.arreter_recherche();
}

#[derive(Serialize)]
pub struct ResultatModules {
    lignes: Vec<LigneModule>,
    unique: Option<u8>,
    assistant: Assistant,
}

#[tauri::command]
pub async fn chercher_modules(etat: State<'_, Etat>) -> Res<ResultatModules> {
    match operation(&etat, Operation::ChercherModules).await? {
        Resultat::Modules { lignes, unique, assistant } => Ok(ResultatModules { lignes, unique, assistant }),
        r => Err(msg!("commande.resultat_inattendu", resultat = format!("{r:?}"))),
    }
}

#[derive(Serialize)]
pub struct ResultatPalinc {
    assistant: Assistant,
    maj: Maj,
}

#[tauri::command]
pub async fn palinc(etat: State<'_, Etat>, action: Action, champs: Champs) -> Res<ResultatPalinc> {
    match operation(&etat, Operation::Palinc { action, champs: Box::new(champs) }).await? {
        Resultat::Palinc { assistant, maj } => Ok(ResultatPalinc { assistant, maj: *maj }),
        r => Err(msg!("commande.resultat_inattendu", resultat = format!("{r:?}"))),
    }
}

/// Écriture atomique du fichier de réglages (partagé avec l'interface Python).
#[tauri::command]
pub async fn enregistrer_reglages(etat: State<'_, Etat>, reglages: Reglages) -> Res<()> {
    let chemin = etat.chemins.reglages.clone();
    etat.retenir_reglages(&reglages); // même si l'écriture échoue : le prochain enregistrement les reprend
    bloquant(move || {
        ecrire_reglages(&chemin, &reglages)
            .map_err(|e| msg!("commande.reglages_non_enregistres", chemin = chemin.display().to_string(), erreur = e.to_string()))
    })
    .await
}

/// Mode de la fenêtre (clé `theme` de reglages.json : system / light / dark) :
/// barre de titre native et `prefers-color-scheme` de la page (Tauri transmet
/// le thème à WebView2). Renvoie le mode effectif (« system » suit Windows).
pub fn appliquer_mode(window: &WebviewWindow, theme: &str) -> Mode {
    let voulu = match theme {
        "light" => Some(Theme::Light),
        "dark" => Some(Theme::Dark),
        _ => None,
    };
    let _ = window.set_theme(voulu);
    if voulu.or_else(|| window.theme().ok()) == Some(Theme::Dark) {
        Mode::Sombre
    } else {
        Mode::Clair
    }
}

/// Fond de la fenêtre (avant l'affichage : couleur « fond » du jeu actif, pas
/// de flash blanc ni noir).
pub fn appliquer_fond(window: &WebviewWindow, hex: &str) {
    if est_hex(hex) {
        let (r, g, b) = rvb(hex);
        let _ = window.set_background_color(Some(Color(r, g, b, 255)));
    }
}

/// Jeu actif au démarrage pour un mode, d'après les préférences validées.
pub fn jeu_au_demarrage(prefs: &Value, mode: Mode) -> Jeu {
    let perso: Vec<Jeu> = preferences::obtenir(prefs, "apparence.jeux_perso")
        .and_then(Value::as_array)
        .map(|l| l.iter().filter_map(|j| apparence::valider_jeu(j).ok()).collect())
        .unwrap_or_default();
    let cle = if mode == Mode::Clair { "apparence.jeu_clair" } else { "apparence.jeu_sombre" };
    let id = preferences::obtenir(prefs, cle).and_then(Value::as_str).unwrap_or_default();
    apparence::jeu_actif(id, mode, &perso).clone()
}

/// Mode choisi par l'utilisateur ; l'interface recalcule ensuite ses couleurs
/// et appelle `appliquer_fenetre`.
#[tauri::command]
pub fn choisir_theme(window: WebviewWindow, theme: String) {
    appliquer_mode(&window, &theme);
}

/// Couleurs de la fenêtre calculées par l'interface : fond et barre de titre
/// (None : barre du système). Renvoie false si Windows ne prend pas en charge
/// la couleur de la barre de titre (Windows 10).
#[tauri::command]
pub fn appliquer_fenetre(window: WebviewWindow, fond: String, barre: Option<BarreTitre>) -> Res<bool> {
    if !est_hex(&fond) || barre.as_ref().is_some_and(|b| ![&b.fond, &b.texte, &b.bordure].iter().all(|c| est_hex(c))) {
        return Err(msg!("commande.couleur_invalide"));
    }
    appliquer_fond(&window, &fond);
    Ok(fenetre::barre_titre(&window, barre.as_ref()))
}

#[tauri::command]
pub fn accent_systeme() -> Option<AccentSysteme> {
    fenetre::accent_systeme()
}

/// Écrit dans preferences.json les valeurs que cette instance a changées
/// ([`Registre`]) ; renvoie les valeurs refusées, qui ne changent rien au fichier.
#[tauri::command]
pub async fn enregistrer_preferences(etat: State<'_, Etat>, preferences: Value) -> Result<Vec<Message>, Message> {
    let registre = Arc::clone(&etat.registre);
    tauri::async_runtime::spawn_blocking(move || registre.enregistrer(&preferences, &horodatage()))
        .await
        .map_err(|e| msg!("preferences.non_enregistrees", chemin = "", erreur = e.to_string()))?
}

/// Heure locale pour le nom d'une copie de sauvegarde (« 20261228-140503 »).
pub fn horodatage() -> String {
    let m = crate::sortie::heure_locale();
    format!("{:04}{:02}{:02}-{:02}{:02}{:02}", m.annee, m.mois, m.jour, m.heure, m.minute, m.seconde)
}

/// Résultat d'un import de jeu de couleurs.
#[derive(Serialize)]
#[serde(tag = "resultat", rename_all = "snake_case")]
pub enum Import {
    Annule,
    Jeu { jeu: Jeu },
    Refus { erreurs: Vec<Message> },
}

/// Exporte un jeu (validé) dans un fichier JSON choisi par l'utilisateur ;
/// renvoie le chemin, ou None si la boîte est fermée. `titre` et `filtre` :
/// textes de la boîte, dans la langue de l'interface.
#[tauri::command]
pub async fn exporter_jeu(app: AppHandle, window: WebviewWindow, jeu: Value, nom_fichier: String, titre: String, filtre: String) -> Result<Option<String>, Vec<Message>> {
    let jeu = apparence::valider_jeu(&jeu)?;
    tauri::async_runtime::spawn_blocking(move || {
        let Some(choix) = app.dialog().file().set_parent(&window).set_title(titre).add_filter(filtre, &["json"]).set_file_name(nom_fichier).blocking_save_file() else {
            return Ok(None);
        };
        let chemin = choix.into_path().map_err(|e| vec![msg!("theme.erreur.fichier", erreur = e.to_string())])?;
        let texte = serde_json::to_string_pretty(&jeu).map_err(|e| vec![msg!("theme.erreur.fichier", erreur = e.to_string())])?;
        std::fs::write(&chemin, texte).map_err(|e| vec![msg!("theme.erreur.fichier", erreur = e.to_string())])?;
        Ok(Some(chemin.display().to_string()))
    })
    .await
    .map_err(|e| vec![msg!("theme.erreur.fichier", erreur = e.to_string())])?
}

/// Importe un jeu depuis un fichier JSON choisi par l'utilisateur, validé comme
/// les préférences (refus motivé, rien n'est corrigé en silence).
#[tauri::command]
pub async fn importer_jeu(app: AppHandle, window: WebviewWindow, titre: String, filtre: String) -> Res<Import> {
    bloquant(move || {
        let Some(choix) = app.dialog().file().set_parent(&window).set_title(titre).add_filter(filtre, &["json"]).blocking_pick_file() else {
            return Ok(Import::Annule);
        };
        let refus = |m: Message| Ok(Import::Refus { erreurs: vec![m] });
        let chemin = match choix.into_path() {
            Ok(c) => c,
            Err(e) => return refus(msg!("theme.erreur.fichier", erreur = e.to_string())),
        };
        match std::fs::metadata(&chemin) {
            Ok(m) if m.len() > IMPORT_MAX => return refus(msg!("theme.erreur.taille", max = (IMPORT_MAX / 1024) as i64)),
            Err(e) => return refus(msg!("theme.erreur.fichier", erreur = e.to_string())),
            Ok(_) => {}
        }
        let octets = match std::fs::read(&chemin) {
            Ok(o) => o,
            Err(e) => return refus(msg!("theme.erreur.fichier", erreur = e.to_string())),
        };
        let octets = octets.strip_prefix(b"\xEF\xBB\xBF".as_slice()).unwrap_or(&octets);
        let v: Value = match std::str::from_utf8(octets).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(t).map_err(|e| e.to_string())) {
            Ok(v) => v,
            Err(e) => return refus(msg!("theme.erreur.json", erreur = e)),
        };
        Ok(match apparence::valider_jeu(&v) {
            Ok(jeu) => Import::Jeu { jeu },
            Err(erreurs) => Import::Refus { erreurs },
        })
    })
    .await
}

/// Exporte tous les paramètres (préférences et reglages.json, validés) dans un
/// fichier JSON choisi par l'utilisateur ; renvoie le chemin, ou None.
#[tauri::command]
pub async fn exporter_parametres(
    app: AppHandle,
    window: WebviewWindow,
    preferences: Value,
    reglages: Reglages,
    nom_fichier: String,
    titre: String,
    filtre: String,
) -> Res<Option<String>> {
    let (prefs, refus) = preferences::valider(&preferences);
    if let Some(m) = refus.into_iter().next() {
        return Err(m);
    }
    let reglages = serde_json::to_value(&reglages).map_err(|e| msg!("brut", texte = e.to_string()))?;
    let texte = serde_json::to_string_pretty(&preferences::exporter(&prefs, &reglages)).map_err(|e| msg!("brut", texte = e.to_string()))?;
    bloquant(move || {
        let Some(choix) = app.dialog().file().set_parent(&window).set_title(titre).add_filter(filtre, &["json"]).set_file_name(nom_fichier).blocking_save_file() else {
            return Ok(None);
        };
        let chemin = choix.into_path().map_err(|e| msg!("theme.erreur.fichier", erreur = e.to_string()))?;
        std::fs::write(&chemin, texte + "\n").map_err(|e| msg!("theme.erreur.fichier", erreur = e.to_string()))?;
        Ok(Some(chemin.display().to_string()))
    })
    .await
}

/// Résultat d'un import de paramètres.
#[derive(Serialize)]
#[serde(tag = "resultat", rename_all = "snake_case")]
pub enum ImportParametres {
    Annule,
    Parametres { preferences: Value, reglages: Reglages },
    Refus { erreurs: Vec<Message> },
}

/// Importe des paramètres exportés, tout ou rien (validation du cœur). Rien
/// n'est écrit ici : l'interface applique, puis enregistre par les chemins
/// habituels (préférences, reglages.json).
#[tauri::command]
pub async fn importer_parametres(app: AppHandle, window: WebviewWindow, titre: String, filtre: String) -> Res<ImportParametres> {
    bloquant(move || {
        let Some(choix) = app.dialog().file().set_parent(&window).set_title(titre).add_filter(filtre, &["json"]).blocking_pick_file() else {
            return Ok(ImportParametres::Annule);
        };
        let refus = |m: Message| Ok(ImportParametres::Refus { erreurs: vec![m] });
        let chemin = match choix.into_path() {
            Ok(c) => c,
            Err(e) => return refus(msg!("theme.erreur.fichier", erreur = e.to_string())),
        };
        match std::fs::metadata(&chemin) {
            Ok(m) if m.len() > IMPORT_MAX => return refus(msg!("theme.erreur.taille", max = (IMPORT_MAX / 1024) as i64)),
            Err(e) => return refus(msg!("theme.erreur.fichier", erreur = e.to_string())),
            Ok(_) => {}
        }
        let octets = match std::fs::read(&chemin) {
            Ok(o) => o,
            Err(e) => return refus(msg!("theme.erreur.fichier", erreur = e.to_string())),
        };
        let octets = octets.strip_prefix(b"\xEF\xBB\xBF".as_slice()).unwrap_or(&octets);
        let v: Value = match std::str::from_utf8(octets).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(t).map_err(|e| e.to_string())) {
            Ok(v) => v,
            Err(e) => return refus(msg!("theme.erreur.json", erreur = e)),
        };
        Ok(match preferences::valider_export(&v) {
            Ok((preferences, reglages)) => ImportParametres::Parametres { preferences, reglages },
            Err(erreurs) => ImportParametres::Refus { erreurs },
        })
    })
    .await
}

/// Ouvre l'Explorateur sur Palinc.log (ou son dossier s'il n'existe pas encore).
#[tauri::command]
pub fn ouvrir_dossier_palinc(etat: State<'_, Etat>) -> Res<()> {
    let p = &etat.chemins.protocole;
    let mut cmd = std::process::Command::new("explorer.exe");
    if p.exists() {
        cmd.arg(format!("/select,{}", p.display()));
    } else {
        std::fs::create_dir_all(&etat.chemins.dossier).map_err(|e| msg!("brut", texte = e.to_string()))?;
        cmd.arg(&etat.chemins.dossier);
    }
    cmd.spawn().map(|_| ()).map_err(|e| msg!("brut", texte = e.to_string()))
}

/// Pannes et états du matériel simulé, pour les captures d'écran : refusé hors
/// `--simulateur`. « debrancher » : adaptateur USB retiré ; « mode_test » :
/// interrupteur de la carte vers le haut ; « ecart » : une palette relue
/// (via 2 à Sierre) diffère de celle envoyée ; « autre_type » : un autre
/// tableau est au bout du câble (R4 différent).
#[tauri::command]
pub fn simulateur(etat: State<'_, Etat>, action: String) -> Res<()> {
    let f = etat.simule.as_ref().ok_or(msg!("commande.simulateur_inactif"))?;
    match action.as_str() {
        "debrancher" => {
            f.cotapi.debrancher();
            f.bus.debrancher();
        }
        "mode_test" => f.cotapi.appareil().test_local = true,
        // Destination réglée par erreur sur 40 palettes et à l'adresse 012
        "module_deregle" => {
            let mut bus = f.bus.appareil();
            if let Some(mut m) = bus.modules.remove(&7) {
                (m.type_module, m.serie, m.position) = (0x01, [0x00, 0x01, 0xE2, 0x40], 39);
                bus.modules.insert(12, m);
            }
        }
        "ecart" => {
            let mut c = f.cotapi.appareil();
            let panneau = etat.service.panneau();
            let via2 = panneau.modules.get(6).or(panneau.modules.last()).ok_or(msg!("commande.via2_absent"))?;
            let mut lignes = c.affiche();
            if let Some(l) = lignes.first_mut() {
                let mut codes: Vec<char> = l.chars().collect();
                if let Some(code) = codes.get_mut(via2.rang) {
                    let p = position_depuis_code(via2.positions, *code).unwrap_or(0);
                    *code = code_palette(via2.positions, ((p + 1) % (via2.positions - 1)) as i32)?;
                }
                *l = codes.into_iter().collect();
            }
            let refs: Vec<&str> = lignes.iter().map(String::as_str).collect();
            c.definir_affichage(&refs);
        }
        "autre_type" => f.cotapi.appareil().definir_configuration("4666666"),
        _ => return Err(msg!("commande.action_inconnue", action = &action)),
    }
    Ok(())
}

/// État de l'interface pendant une capture d'écran (`--capture`) : écrit dans
/// le dossier des réglages imposés, relu par outils/captures.ps1.
#[tauri::command]
pub fn temoin_capture(etat: State<'_, Etat>, contenu: String) -> Res<()> {
    if etat.demarrage.capture.is_none() {
        return Err(msg!("commande.hors_capture"));
    }
    std::fs::write(etat.chemins.dossier.join("capture-temoin.json"), contenu).map_err(|e| msg!("brut", texte = e.to_string()))
}

/// Rapport de diagnostic (cœur : `diagnostic::rapport`, anonymisé) dans un
/// fichier texte choisi par l'utilisateur ; renvoie le chemin, ou None.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn exporter_diagnostic(
    etat: State<'_, Etat>,
    app: AppHandle,
    window: WebviewWindow,
    journal: Vec<String>,
    preferences: Value,
    reglages: Reglages,
    langue: String,
    nom_fichier: String,
    titre: String,
    filtre: String,
) -> Res<Option<String>> {
    let d = &etat.demarrage;
    let crash = std::fs::read_to_string(&etat.chemins.crash).ok();
    let profil = std::env::var("USERPROFILE").ok();
    let reglages = serde_json::to_value(&reglages).map_err(|e| msg!("brut", texte = e.to_string()))?;
    let dossier = etat.chemins.panneaux.clone();
    let utilises = etat.service.tableaux_utilises();
    let journal = bloquant(move || {
        let (mut importes, _) = panneau::charger_dossier(&dossier);
        importes.extend(utilises); // un fichier a pu changer ou disparaître depuis
        Ok(masquer_textes(&journal, &textes_prives(&importes)))
    })
    .await?;
    let texte = rapport(&Diagnostic {
        version: &d.version,
        build: &d.build.texte(),
        windows: &d.windows,
        webview: &d.webview,
        langue: &langue,
        simulateur: d.simulateur,
        reglages: &reglages,
        preferences: &preferences,
        journal: &journal,
        crash: crash.as_deref(),
        profil: profil.as_deref(),
    });
    bloquant(move || {
        let Some(choix) = app.dialog().file().set_parent(&window).set_title(titre).add_filter(filtre, &["txt"]).set_file_name(nom_fichier).blocking_save_file() else {
            return Ok(None);
        };
        let chemin = choix.into_path().map_err(|e| msg!("theme.erreur.fichier", erreur = e.to_string()))?;
        std::fs::write(&chemin, texte).map_err(|e| msg!("theme.erreur.fichier", erreur = e.to_string()))?;
        Ok(Some(chemin.display().to_string()))
    })
    .await
}

/// Position et taille actuelles (enregistrées par l'interface à la fermeture) ;
/// None si la fenêtre est réduite.
#[tauri::command]
pub fn geometrie_fenetre(window: WebviewWindow) -> Option<fenetre::Geometrie> {
    if window.is_minimized().unwrap_or(true) {
        return None;
    }
    let p = window.outer_position().ok()?;
    // zone client : `set_size` à la restauration règle la zone client
    let t = window.inner_size().ok()?;
    Some(fenetre::Geometrie { x: p.x, y: p.y, largeur: t.width, hauteur: t.height, agrandie: window.is_maximized().unwrap_or(false) })
}

/// Langue choisie dans l'interface (code effectif : fr, de, it, en ; pseudo
/// : français) : titre de la fenêtre traduit.
#[tauri::command]
pub fn definir_langue(etat: State<'_, Etat>, window: WebviewWindow, langue: String) {
    let l = flapflap_core::message::resoudre_langue(&langue, &etat.demarrage.langues_systeme);
    etat.langue.definir(l);
    let _ = window.set_title(&titre(&etat.service, etat.demarrage.simulateur).rendre(l));
}

/// Arguments du processus relancé : ceux de celui-ci, sans `--simulateur` ni
/// `--capture <scénario>`, plus `--simulateur` si demandé (`--reglages <f>`
/// gardé).
pub fn arguments_relance(actuels: impl IntoIterator<Item = String>, simulateur: bool) -> Vec<String> {
    let mut sortie = Vec::new();
    let mut actuels = actuels.into_iter();
    while let Some(a) = actuels.next() {
        match a.as_str() {
            "--simulateur" => {}
            "--capture" => {
                actuels.next();
            }
            _ => sortie.push(a),
        }
    }
    if simulateur {
        sortie.push("--simulateur".into());
    }
    sortie
}

/// Relance avec ou sans le matériel simulé (assistant de démarrage, section
/// Avancé) : nouveau processus, puis fin de celui-ci, comme `quitter`
/// (l'interface a déjà enregistré réglages et préférences). Instance unique :
/// seul le vrai matériel la demande, et le processus simulé ne la tient pas.
#[tauri::command]
pub fn relancer(app: AppHandle, simulateur: bool) -> Res<()> {
    let impossible = |e: std::io::Error| msg!("relance.impossible", erreur = depuis_io(&e));
    let exe = std::env::current_exe().map_err(impossible)?;
    std::process::Command::new(exe).args(arguments_relance(std::env::args().skip(1), simulateur)).spawn().map_err(impossible)?;
    app.exit(0);
    Ok(())
}

/// Fermeture demandée par l'interface, une fois les réglages enregistrés.
#[tauri::command]
pub fn quitter(app: AppHandle) {
    app.exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Page rechargée : les réglages changés depuis le lancement restent.
    #[test]
    fn page_rechargee_avec_les_derniers_reglages() {
        let service = Arc::new(crate::panneaux::tests::service());
        let chemins = Chemins::new(true, Some(std::env::temp_dir().join("flapflap-jamais-ecrit").join("reglages.json")));
        let lu = preferences::charger(&chemins.preferences, "h");
        let etat = Etat {
            demarrage: Demarrage {
                reglages: Reglages::default(),
                erreurs_reglages: vec![],
                preferences: lu.preferences.clone(),
                erreurs_preferences: vec![],
                chemin_preferences: String::new(),
                accent_systeme: None,
                langues_systeme: vec![],
                build: InfoBuild::actuel(),
                windows: String::new(),
                webview: String::new(),
                chemin_reglages: String::new(),
                chemin_protocole: String::new(),
                version: String::new(),
                simulateur: true,
                capture: None,
                panneau: vue_courante(&service),
                erreurs_panneaux: vec![],
                chemin_panneaux: String::new(),
            },
            registre: Arc::new(Registre::new(chemins.preferences.clone(), &lu)),
            service,
            chemins,
            simule: None,
            langue: Langue::new("fr"),
            reglages: Mutex::new(Reglages::default()),
        };
        assert_eq!(etat.demarrage_actuel().reglages, Reglages::default());
        let changes = Reglages { port: "COM7".into(), adresse: 4, theme: "dark".into(), ..Reglages::default() };
        etat.retenir_reglages(&changes);
        assert_eq!(etat.demarrage_actuel().reglages, changes);
    }
}
