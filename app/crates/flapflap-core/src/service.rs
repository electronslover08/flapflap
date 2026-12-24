//! Le fil série : il possède le port, exécute les opérations une par une et
//! entretient l'affichage. Portage des actions de fia_gui.py (connexion,
//! affichage, vérification, effacement, lecture de l'état, BREAK, recherches,
//! maintien, assistant Palinc, perte de liaison), mêmes messages au journal.
//!
//! - Une opération demandée pendant une autre est refusée aussitôt
//!   (« Une opération est déjà en cours. »), comme dans l'interface Python.
//! - « Arrêter » une recherche lève un drapeau, sans attendre son tour.
//! - Entre deux opérations, le fil attend l'échéance du maintien : renvoi de
//!   l'affichage toutes les 3 min en envoi seul, S0 chaque minute en relecture.
//! - Une erreur d'entrée-sortie (adaptateur débranché) ferme la liaison.
//! - Sur le vrai matériel, toute action qui modifierait un module en direct
//!   (adresse, calibration) est refusée. Seule écriture permise : « Réparer le
//!   module », par le contrôleur, après lecture, sauvegarde et confirmation.
//!
//! Le service ne connaît pas Tauri : il parle à l'interface par le trait
//! `Sortie` et ouvre ses ports par le trait `Fabrique` (vrai port ou matériel
//! simulé). Les tests l'utilisent tel quel, avec l'horloge virtuelle.

use serde::{Deserialize, Serialize};
use std::io;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use crate::bus_modules::{decrire_type, BusModules};
use crate::cotapi::*;
use crate::horloge::{HeureLocale, Horloge};
use crate::liaison::Liaison;
use crate::message::{depuis_io, Message as Msg, Param};
use crate::msg;
use crate::modules_cotapi::{adresses_cherchees, autres_adresses, Fiche, ModulesCotapi, Reponse, ATTENDUES};
use crate::palinc::{Action, Assistant, Champs, Contexte, LigneModule, Maj};
use crate::port::{lister_ports, Format, InfoPort, Port, PortSerie};
use crate::reglages::{DELAI_VERIF_MAX, DELAI_VERIF_MIN};
use crate::reparation::Sauvegarde;
use crate::simulateur::bus::{Bus, ModuleSimule};
use crate::simulateur::cotapi::Cotapi;
use crate::simulateur::modules_cotapi::CotapiModules;
use crate::simulateur::{Muet, PortSimule, Temoin};
use crate::tables::{champs, tables};
use crate::{Journal, Niveau};

mod programmation;

/// Attente d'une réponse complète du COTAP-I.
const DELAI_REPONSE_TABLEAU: Duration = Duration::from_secs(1);
/// Recherche de l'adresse : délai court par adresse (~45 s pour 256).
const DELAI_RECHERCHE: Duration = Duration::from_millis(150);
/// Attente après le BREAK du bouton « Réinitialiser ».
const ATTENTE_APRES_REINIT: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cible {
    /// Contrôleur COTAP-I (RS232, 9600 7E1).
    Tableau,
    /// Bus des modules (RS485, 19200 8N2).
    Modules,
    /// Modules à travers le contrôleur COTAP-I (RS232, 9600 7E1) : lecture.
    ModulesCotapi,
}

impl Cible {
    /// « Tableau (contrôleur COTAP-I) », « Modules (programmation, bus direct) »
    /// (textes de fr.json, égaux à ceux de la table : tests/messages.rs).
    pub fn libelle(self) -> Msg {
        match self {
            Cible::Tableau => msg!("cible.tableau"),
            Cible::Modules => msg!("cible.modules"),
            Cible::ModulesCotapi => msg!("cible.modules_cotapi"),
        }
    }

    fn exemple_format(self) -> &'static str {
        match self {
            Cible::Tableau | Cible::ModulesCotapi => "7E1 ou 8N1",
            Cible::Modules => "8N2 ou 8N1",
        }
    }
}

/// État de la liaison montré par l'interface (en-tête, boutons).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct EtatService {
    pub connecte: bool,
    pub cible: Option<Cible>,
    pub port: Option<String>,
    pub occupe: bool,
    /// Recherche en cours (le bouton devient « Arrêter »).
    pub recherche: Option<Cible>,
    /// Matériel simulé (`--simulateur`).
    pub simulateur: bool,
}

/// Réglages de l'interface utiles au fil série, transmis dès qu'ils changent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct Parametres {
    pub envoi_seul: bool,
    pub maintenir: bool,
    pub adresse: u8,
}

impl Default for Parametres {
    fn default() -> Self {
        Parametres { envoi_seul: true, maintenir: true, adresse: ADRESSE_DEFAUT }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct ParametresConnexion {
    pub port: String,
    pub bauds: u32,
    pub format: String,
    pub cible: Cible,
    /// RTS levé seulement pendant l'émission (sinon levé en permanence).
    pub rts_emission: bool,
}

/// Ce que le service signale à l'interface.
pub trait Sortie: Send + Sync {
    fn journal(&self, message: &Msg, niveau: Niveau);
    fn etat(&self, etat: &EtatService);
    /// Alertes du tableau (S0, S1...) : barre d'état ; liste vide = effacer.
    fn alertes(&self, alertes: &[Msg]);
    /// Relecture R2 : position de chaque module (None : code inconnu ; tout
    /// None : réponse illisible).
    fn relu(&self, positions: Option<&[Option<i32>]>);
    /// Recherche des modules : adresse interrogée (None : fin).
    fn progression(&self, adresse: Option<u8>);
}

/// Ouverture des ports : vrais ports série, ou matériel simulé.
pub trait Fabrique: Send + Sync {
    fn lister(&self) -> Result<Vec<InfoPort>, String>;
    fn ouvrir(&self, nom: &str, format: Format, cible: Cible) -> Result<Box<dyn Port>, String>;
    fn simulateur(&self) -> bool {
        false
    }
}

pub struct FabriqueReelle;

impl Fabrique for FabriqueReelle {
    fn lister(&self) -> Result<Vec<InfoPort>, String> {
        lister_ports()
    }

    fn ouvrir(&self, nom: &str, format: Format, _cible: Cible) -> Result<Box<dyn Port>, String> {
        Ok(Box::new(PortSerie::ouvrir(nom, format)?))
    }
}

/// Matériel simulé du mode `--simulateur` : un COTAP-I (adresse 020, une
/// face) et un bus de 8 modules (adresses 0 à 7, ordre du message) plus un
/// module neuf (255). Il ne répond qu'à la bonne vitesse et au bon format.
pub struct FabriqueSimulee {
    pub horloge: Arc<dyn Horloge>,
    pub cotapi: Temoin<Cotapi>,
    pub bus: Temoin<Bus>,
}

pub const PORT_SIMULE: &str = "COM-SIM";

impl FabriqueSimulee {
    pub fn new(horloge: Arc<dyn Horloge>) -> Self {
        // huit modules, avec les types lus sur le tableau de référence : Retard y
        // répond 01, pas le type 41 prévu par sa largeur
        let modules = champs().iter().enumerate().map(|(i, c)| {
            let type_module = if c.cle == "retard" { 0x01 } else { crate::reparation::type_sierre(c).unwrap_or(0x02) };
            (i as u8, ModuleSimule::new(c.neutre() as u8, type_module, [0, 0, 0x4E, 0x21 + i as u8]))
        });
        // --simulateur répond comme le vrai tableau (2 faces, la 2e absente)
        let mut cotapi = Cotapi::new(ADRESSE_DEFAUT, 2);
        cotapi.comme_sierre = true;
        FabriqueSimulee {
            horloge,
            cotapi: Temoin::new(cotapi),
            bus: Temoin::new(Bus::new(modules)),
        }
    }
}

impl Fabrique for FabriqueSimulee {
    fn lister(&self) -> Result<Vec<InfoPort>, String> {
        Ok(vec![InfoPort { nom: PORT_SIMULE.into(), description: msg!("service.materiel_simule").into() }])
    }

    fn ouvrir(&self, nom: &str, format: Format, cible: Cible) -> Result<Box<dyn Port>, String> {
        let h = Arc::clone(&self.horloge);
        let texte = format.texte();
        Ok(match cible {
            Cible::Tableau if format.bauds == 9600 && texte == "7E1" => {
                Box::new(PortSimule::avec(nom, self.cotapi.clone(), format, h))
            }
            Cible::Modules if format.bauds == 19200 && texte == "8N2" => {
                Box::new(PortSimule::avec(nom, self.bus.clone(), format, h))
            }
            Cible::ModulesCotapi if format.bauds == 9600 && texte == "7E1" => {
                let appareil = CotapiModules { cotapi: self.cotapi.clone(), bus: self.bus.clone() };
                Box::new(PortSimule::new(nom, appareil, format, h))
            }
            _ => Box::new(PortSimule::new(nom, Muet, format, h)),
        })
    }

    fn simulateur(&self) -> bool {
        true
    }
}

/// Opérations exécutées par le fil série.
#[derive(Debug)]
pub enum Operation {
    Connecter(ParametresConnexion),
    Deconnecter,
    Afficher { positions: Vec<i32>, verifier: bool, delai: u32 },
    Effacer,
    LireEtat,
    Reinitialiser,
    ChercherTableau,
    ChercherModules,
    Palinc { action: Action, champs: Box<Champs> },
}

impl Operation {
    /// Nom dans les messages d'erreur (comme `_lancer(nom, ...)`).
    fn nom(&self) -> Msg {
        match self {
            Operation::Connecter(_) => msg!("operation.connexion"),
            Operation::Deconnecter => msg!("operation.deconnexion"),
            Operation::Afficher { .. } => msg!("operation.affichage"),
            Operation::Effacer => msg!("operation.effacement"),
            Operation::LireEtat => msg!("operation.lecture"),
            Operation::Reinitialiser => msg!("operation.reinitialisation"),
            Operation::ChercherTableau => msg!("operation.recherche"),
            Operation::ChercherModules => msg!("operation.recherche_modules"),
            Operation::Palinc { action, .. } => match action {
                Action::Suivant => msg!("operation.palinc"),
                Action::Tourner => msg!("operation.tourner"),
                Action::Pulse1 | Action::Pulse2 => msg!("operation.pulse"),
                Action::Lire => msg!("operation.lecture_module"),
                Action::Aller => msg!("operation.aller"),
                Action::Pas => msg!("operation.pas"),
                Action::Zero => msg!("operation.zero"),
                Action::Reparer => msg!("operation.reparer"),
                Action::Sauvegarder => msg!("operation.sauvegarder"),
                Action::Tester => msg!("operation.tester"),
                _ => msg!("operation.palinc"),
            },
        }
    }

    fn recherche(&self) -> Option<Cible> {
        match self {
            Operation::ChercherTableau => Some(Cible::Tableau),
            // le test des positions s'arrête comme une recherche
            Operation::ChercherModules | Operation::Palinc { action: Action::Tester, .. } => Some(Cible::Modules),
            _ => None,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Resultat {
    Rien,
    /// Recherche de l'adresse du tableau : première adresse trouvée.
    Adresse(Option<u8>),
    /// Recherche des modules : lignes trouvées, adresse si un seul module.
    Modules { lignes: Vec<LigneModule>, unique: Option<u8>, assistant: Assistant },
    Palinc { assistant: Assistant, maj: Box<Maj> },
}

/// Trame d'affichage d'une composition : (lisible, hexa).
pub fn composer(positions: &[i32], adresse: u8) -> Result<(String, String), Msg> {
    let face = codes_face(positions)?;
    let trame = message_affichage(adresse, &[&face])?;
    Ok((lisible(&trame), hexa(&trame)))
}

enum Message {
    Operation(Operation, mpsc::Sender<Result<Resultat, Msg>>),
    Replanifier,
    Tic(mpsc::Sender<()>),
}

struct Partage {
    occupe: AtomicBool,
    arret: AtomicBool,
    verbeux: Arc<AtomicBool>,
    parametres: Mutex<Parametres>,
    etat: Mutex<EtatService>,
    sortie: Arc<dyn Sortie>,
    fabrique: Arc<dyn Fabrique>,
}

fn verrou<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl Partage {
    fn journal(&self, message: Msg, niveau: Niveau) {
        self.sortie.journal(&message, niveau);
    }

    fn publier(&self, f: impl FnOnce(&mut EtatService)) {
        let etat = {
            let mut e = verrou(&self.etat);
            f(&mut e);
            e.clone()
        };
        self.sortie.etat(&etat);
    }

    fn parametres(&self) -> Parametres {
        *verrou(&self.parametres)
    }
}

/// Dépendances du service.
pub struct Config {
    pub fabrique: Arc<dyn Fabrique>,
    pub horloge: Arc<dyn Horloge>,
    pub sortie: Arc<dyn Sortie>,
    pub heure: HeureLocale,
    /// Palinc.log.
    pub chemin_protocole: PathBuf,
}

/// Accès au fil série (partagé par les commandes de l'interface).
pub struct Service {
    tx: mpsc::Sender<Message>,
    partage: Arc<Partage>,
}

impl Service {
    pub fn demarrer(cfg: Config) -> Service {
        let partage = Arc::new(Partage {
            occupe: AtomicBool::new(false),
            arret: AtomicBool::new(false),
            verbeux: Arc::new(AtomicBool::new(false)),
            parametres: Mutex::new(Parametres::default()),
            etat: Mutex::new(EtatService { simulateur: cfg.fabrique.simulateur(), ..EtatService::default() }),
            sortie: Arc::clone(&cfg.sortie),
            fabrique: Arc::clone(&cfg.fabrique),
        });
        let (tx, rx) = mpsc::channel();
        let mut fil = Fil {
            cfg,
            partage: Arc::clone(&partage),
            connexion: None,
            derniere_trame: None,
            prochain_maintien: None,
            assistant: Assistant::default(),
            fiches: None,
            lu: None,
            attente: None,
            calibre: None,
        };
        std::thread::Builder::new()
            .name("serie".into())
            .spawn(move || fil.boucle(rx))
            .expect("impossible de créer le fil série");
        Service { tx, partage }
    }

    /// Exécute une opération et attend sa fin. Refusée si une autre est en
    /// cours ; une erreur est déjà écrite au journal.
    pub fn executer(&self, op: Operation) -> Result<Resultat, Msg> {
        let p = &self.partage;
        if matches!(op, Operation::Deconnecter) && p.occupe.load(Ordering::Acquire) {
            p.arret.store(true, Ordering::Release);
            let m = msg!("service.attendre_fin");
            p.journal(m.clone(), Niveau::Alerte);
            return Err(m);
        }
        if p.occupe.swap(true, Ordering::AcqRel) {
            p.journal(msg!("service.occupe"), Niveau::Alerte);
            return Err(msg!("service.occupe"));
        }
        let recherche = op.recherche();
        if recherche.is_some() {
            p.arret.store(false, Ordering::Release);
        }
        p.publier(|e| {
            e.occupe = true;
            e.recherche = recherche;
        });
        let (tx, rx) = mpsc::channel();
        if self.tx.send(Message::Operation(op, tx)).is_err() {
            return Err(msg!("service.fil_arrete"));
        }
        rx.recv().unwrap_or_else(|_| Err(msg!("service.fil_s_est_arrete")))
    }

    /// Avant l'installation d'une mise à jour, qui termine le processus : ferme
    /// le port et garde le fil série réservé, pour qu'aucune opération ne
    /// commence plus. Refusé pendant une opération, et tant que les modules
    /// sont connectés : une calibration en cours se fait en plusieurs
    /// opérations, l'interrompre laisserait le module sans zéro.
    pub fn reserver_arret(&self) -> Result<(), Msg> {
        let e = self.etat();
        if e.occupe {
            return Err(msg!("maj.attendre_fin"));
        }
        if e.connecte {
            if e.cible != Some(Cible::Tableau) {
                return Err(msg!("maj.modules_connectes"));
            }
            self.executer(Operation::Deconnecter)?;
        }
        if self.partage.occupe.swap(true, Ordering::AcqRel) {
            return Err(msg!("maj.attendre_fin"));
        }
        if self.etat().connecte {
            // reconnecté entre la fermeture et la réservation
            self.partage.occupe.store(false, Ordering::Release);
            return Err(msg!("maj.attendre_fin"));
        }
        self.partage.publier(|e| e.occupe = true);
        Ok(())
    }

    /// L'installation n'a pas démarré : le fil série est rendu.
    pub fn liberer_arret(&self) {
        self.partage.occupe.store(false, Ordering::Release);
        self.partage.publier(|e| e.occupe = false);
    }

    /// Arrête la recherche en cours (recherche des adresses ou des modules).
    pub fn arreter_recherche(&self) {
        self.partage.arret.store(true, Ordering::Release);
    }

    /// Réglages de l'interface (liaison, maintien, adresse) : le maintien est
    /// replanifié.
    pub fn parametres(&self, p: Parametres) {
        let ancien = std::mem::replace(&mut *verrou(&self.partage.parametres), p);
        if ancien.envoi_seul != p.envoi_seul || ancien.maintenir != p.maintenir {
            let _ = self.tx.send(Message::Replanifier);
        }
    }

    /// Journal détaillé des octets, pendant la liaison comme avant.
    pub fn detail_octets(&self, actif: bool) {
        self.partage.verbeux.store(actif, Ordering::Relaxed);
    }

    pub fn etat(&self) -> EtatService {
        verrou(&self.partage.etat).clone()
    }

    pub fn lister_ports(&self) -> Result<Vec<InfoPort>, String> {
        self.partage.fabrique.lister()
    }

    /// Fait vérifier l'échéance du maintien maintenant (tests, horloge virtuelle).
    pub fn tic(&self) {
        let (tx, rx) = mpsc::channel();
        if self.tx.send(Message::Tic(tx)).is_ok() {
            let _ = rx.recv();
        }
    }
}

/// Champs de l'écran après la lecture d'un module par le COTAP-I.
enum Connexion {
    Tableau(Liaison),
    Modules(BusModules),
    ModulesCotapi(ModulesCotapi),
}

/// Échec d'une opération : entrée-sortie (perte de liaison possible) ou
/// message déjà écrit au journal.
enum Echec {
    Io(io::Error),
    Message(Msg),
}

impl From<io::Error> for Echec {
    fn from(e: io::Error) -> Self {
        Echec::Io(e)
    }
}

struct Fil {
    cfg: Config,
    partage: Arc<Partage>,
    connexion: Option<Connexion>,
    derniere_trame: Option<Vec<u8>>,
    prochain_maintien: Option<Duration>,
    assistant: Assistant,
    /// Modules de la dernière recherche menée au bout sur cette liaison.
    fiches: Option<Vec<Fiche>>,
    /// Dernier module lu : [Suivant] ne part jamais de valeurs supposées.
    lu: Option<Fiche>,
    /// Écriture sauvegardée, en attente de confirmation.
    attente: Option<programmation::Attente>,
    /// Module dont la calibration guidée a commencé, et sa sauvegarde.
    calibre: Option<(u8, Sauvegarde)>,
}

impl Fil {
    fn boucle(&mut self, rx: mpsc::Receiver<Message>) {
        loop {
            let message = match self.prochain_maintien {
                Some(t) => {
                    let reste = t.saturating_sub(self.cfg.horloge.maintenant());
                    match rx.recv_timeout(reste) {
                        Ok(m) => m,
                        Err(RecvTimeoutError::Timeout) => {
                            self.verifier_maintien();
                            continue;
                        }
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                }
                None => match rx.recv() {
                    Ok(m) => m,
                    Err(_) => break,
                },
            };
            match message {
                Message::Operation(op, reponse) => {
                    let r = self.operation(op);
                    self.partage.occupe.store(false, Ordering::Release);
                    self.partage.publier(|e| {
                        e.occupe = false;
                        e.recherche = None;
                    });
                    let _ = reponse.send(r);
                }
                Message::Replanifier => self.planifier_maintien(),
                Message::Tic(reponse) => {
                    self.verifier_maintien();
                    let _ = reponse.send(());
                }
            }
        }
    }

    fn journal(&self, message: Msg, niveau: Niveau) {
        self.partage.journal(message, niveau);
    }

    fn operation(&mut self, op: Operation) -> Result<Resultat, Msg> {
        let nom = op.nom();
        match self.executer(op) {
            Ok(r) => Ok(r),
            Err(Echec::Message(m)) => Err(m),
            Err(Echec::Io(e)) if e.kind() == io::ErrorKind::InvalidInput => {
                let m = depuis_io(&e);
                self.journal(m.clone(), Niveau::Erreur);
                Err(m)
            }
            Err(Echec::Io(e)) => {
                let m = msg!("service.erreur_operation", operation = nom, erreur = depuis_io(&e));
                self.journal(m.clone(), Niveau::Erreur);
                self.perte_liaison();
                Err(m)
            }
        }
    }

    fn executer(&mut self, op: Operation) -> Result<Resultat, Echec> {
        match op {
            Operation::Connecter(p) => self.connecter(p),
            Operation::Deconnecter => {
                self.prochain_maintien = None;
                self.connexion = None; // ferme le port
                self.partage.publier(|e| {
                    e.connecte = false;
                    e.cible = None;
                    e.port = None;
                });
                self.journal(msg!("service.deconnecte"), Niveau::Info);
                Ok(Resultat::Rien)
            }
            Operation::Afficher { positions, verifier, delai } => self.afficher(&positions, verifier, delai),
            Operation::Effacer => self.effacer(),
            Operation::LireEtat => {
                let adresse = self.partage.parametres().adresse;
                self.liaison()?;
                self.journal(msg!("service.lecture_etat", adresse = format!("{adresse:03}")), Niveau::Info);
                self.questionner_journal(adresse, "M2S0S1S2S3S4R4R3R2R1")?;
                Ok(Resultat::Rien)
            }
            Operation::Reinitialiser => {
                self.liaison()?.envoyer_break(ATTENTE_APRES_REINIT)?;
                self.journal(msg!("service.break_envoye"), Niveau::Ok);
                Ok(Resultat::Rien)
            }
            Operation::ChercherTableau => self.chercher_tableau(),
            Operation::ChercherModules => self.chercher_modules(),
            Operation::Palinc { action, champs } => self.palinc(action, &champs),
        }
    }

    fn erreur(&self, m: Msg) -> Echec {
        self.journal(m.clone(), Niveau::Erreur);
        Echec::Message(m)
    }

    fn liaison(&mut self) -> Result<&mut Liaison, Echec> {
        match &mut self.connexion {
            Some(Connexion::Tableau(l)) => Ok(l),
            _ => Err(Echec::Message(msg!("service.pas_connecte_tableau"))),
        }
    }

    fn connecter(&mut self, p: ParametresConnexion) -> Result<Resultat, Echec> {
        if self.connexion.is_some() {
            return Err(self.erreur(msg!("service.deja_connecte")));
        }
        let port = p.port.trim().to_owned();
        if port.is_empty() {
            return Err(self.erreur(msg!("service.choisir_port")));
        }
        let impossible = |e: Param| msg!("service.ouverture_impossible", port = &port, erreur = e);
        let format =
            Format::lire(p.bauds, &p.format, p.cible.exemple_format()).map_err(|e| self.erreur(impossible(e.into())))?;
        let ouvert = self.cfg.fabrique.ouvrir(&port, format, p.cible).map_err(|e| self.erreur(impossible(e.into())))?;
        let sortie = Arc::clone(&self.partage.sortie);
        let octets: Journal = Arc::new(move |m: Msg| sortie.journal(&m, Niveau::Octets));
        let h = Arc::clone(&self.cfg.horloge);
        let v = Arc::clone(&self.partage.verbeux);
        let connexion = match p.cible {
            Cible::Tableau => {
                Liaison::new(ouvert, h, DELAI_REPONSE_TABLEAU, v, octets, p.rts_emission).map(Connexion::Tableau)
            }
            Cible::Modules => BusModules::new(ouvert, h, v, octets, p.rts_emission).map(Connexion::Modules),
            // RTS levé en permanence sur ce chemin, comme Palinc_Test
            Cible::ModulesCotapi => Liaison::new(ouvert, h, DELAI_REPONSE_TABLEAU, v, octets, false)
                .map(|l| Connexion::ModulesCotapi(ModulesCotapi::new(l, self.partage.parametres().adresse))),
        }
        .map_err(|e| self.erreur(impossible(depuis_io(&e).into())))?;
        self.connexion = Some(connexion);
        self.partage.publier(|e| {
            e.connecte = true;
            e.cible = Some(p.cible);
            e.port = Some(port.clone());
        });
        self.journal(
            msg!(
                "service.port_ouvert",
                port = &port,
                bauds = p.bauds.to_string(),
                format = format.texte(),
                cible = p.cible.libelle(),
            ),
            Niveau::Ok,
        );
        if p.cible == Cible::Modules {
            self.journal(msg!("service.mode_modules"), Niveau::Alerte);
            return Ok(Resultat::Rien);
        }
        if p.cible == Cible::ModulesCotapi {
            self.preparer_cotapi()?;
            return Ok(Resultat::Rien);
        }
        let param = self.partage.parametres();
        if param.envoi_seul {
            self.journal(msg!("service.envoi_seul"), Niveau::Info);
            return Ok(Resultat::Rien);
        }
        self.questionner_journal(param.adresse, "M2S0S1S3S4R4")?;
        self.planifier_maintien();
        Ok(Resultat::Rien)
    }

    /// Questions avec journal, alertes et relecture R2 (`_questionner`).
    fn questionner_journal(&mut self, adresse: u8, questions: &str) -> Result<Option<Vec<String>>, Echec> {
        let r = self.liaison()?.questionner(adresse, questions, ESSAIS_QUESTION)?;
        if r.brut.is_empty() {
            self.journal(msg!("service.pas_de_reponse", adresse = format!("{adresse:03}")), Niveau::Erreur);
            return Ok(None);
        }
        let q = decouper_questions(questions);
        for ligne in formater_reponses(&q, &r.reponses) {
            // niveau choisi sur le texte français de référence, comme avant les codes
            let texte = ligne.to_string();
            let alerte = texte.contains('!') || texte.contains("IGNORÉ") || texte.to_lowercase().contains("erreur");
            self.journal(ligne, if alerte { Niveau::Alerte } else { Niveau::Info });
        }
        let alertes = alertes_etat(&q, &r.reponses);
        for a in &alertes {
            self.journal(msg!("service.alerte", alerte = a), Niveau::Erreur);
        }
        self.partage.sortie.alertes(&alertes);
        if let Some(i) = q.iter().position(|x| x == "R2") {
            if let Some(rep) = r.reponses.get(i) {
                let lignes = lignes_readback(rep, "R2");
                let positions = lignes.first().and_then(|l| positions_depuis_codes(l));
                self.partage.sortie.relu(positions.as_deref());
            }
        }
        Ok(Some(r.reponses))
    }

    fn afficher(&mut self, positions: &[i32], verifier: bool, delai: u32) -> Result<Resultat, Echec> {
        let param = self.partage.parametres();
        let adresse = param.adresse;
        let trame = codes_face(positions)
            .and_then(|f| message_affichage(adresse, &[&f]))
            .map_err(|e| self.erreur(msg!("service.affichage_impossible", erreur = e)))?;
        self.liaison()?;
        let envoi_seul = param.envoi_seul;
        if !envoi_seul {
            if let Some(reps) = self.questionner_journal(adresse, "M2S0S1")? {
                if reps.first().and_then(|r| caractere_status(r, "S0")).is_some_and(s0_mode_test) {
                    self.journal(msg!("service.texte_ignore"), Niveau::Erreur);
                }
            }
        }
        self.liaison()?.envoyer(&trame)?;
        self.journal(msg!("service.envoye", trame = lisible(&trame)), Niveau::Ok);
        self.derniere_trame = Some(trame);
        if verifier && !envoi_seul {
            let delai = delai.clamp(DELAI_VERIF_MIN, DELAI_VERIF_MAX);
            self.journal(msg!("service.verification", delai = delai.to_string()), Niveau::Info);
            self.cfg.horloge.attendre(Duration::from_secs(delai as u64));
            if let Some(reps) = self.questionner_journal(adresse, "S0R1R2")? {
                if reps.len() >= 2 {
                    let r1 = lignes_readback(&reps[1], "R1");
                    if r1.first().is_some_and(|l| l.chars().all(|c| c == '0')) {
                        self.journal(msg!("service.palettes_en_place"), Niveau::Ok);
                    } else {
                        self.journal(msg!("service.palette_mal_placee"), Niveau::Alerte);
                    }
                }
            }
        }
        self.planifier_maintien();
        Ok(Resultat::Rien)
    }

    fn effacer(&mut self) -> Result<Resultat, Echec> {
        let param = self.partage.parametres();
        let neutre: String = std::iter::repeat_n(tables().neutre, NB_MODULES).collect();
        let trame = message_affichage(param.adresse, &[&neutre]).map_err(|e| self.erreur(e))?;
        self.liaison()?;
        if !param.envoi_seul {
            self.questionner_journal(param.adresse, "M2S0")?;
        }
        self.liaison()?.envoyer(&trame)?;
        self.derniere_trame = Some(trame);
        self.journal(msg!("service.neutre"), Niveau::Ok);
        Ok(Resultat::Rien)
    }

    fn chercher_tableau(&mut self) -> Result<Resultat, Echec> {
        self.liaison()?;
        self.journal(msg!("service.recherche_tableau"), Niveau::Info);
        let partage = Arc::clone(&self.partage);
        let liaison = self.liaison()?;
        let ancien = std::mem::replace(&mut liaison.timeout, DELAI_RECHERCHE);
        let mut trouves = Vec::new();
        let resultat = (|| -> io::Result<()> {
            for a in 0..=255u8 {
                if partage.arret.load(Ordering::Acquire) {
                    partage.journal(msg!("service.recherche_arretee"), Niveau::Alerte);
                    break;
                }
                if a % 32 == 0 {
                    partage.journal(
                        msg!("service.recherche_plage", debut = format!("{a:03}"), fin = format!("{:03}", a.saturating_add(31))),
                        Niveau::Info,
                    );
                }
                let r = liaison.questionner(a, "S0", ESSAIS_QUESTION)?;
                if r.reponses.first().is_some_and(|s| !s.is_empty()) {
                    trouves.push(a);
                    let liste: Vec<String> = r.reponses.iter().map(|s| format!("'{s}'")).collect();
                    partage.journal(
                        msg!("service.tableau_trouve", adresse = format!("{a:03}"), reponses = liste.join(", ")),
                        Niveau::Ok,
                    );
                }
            }
            Ok(())
        })();
        liaison.timeout = ancien;
        resultat?;
        if trouves.is_empty() && !self.partage.arret.load(Ordering::Acquire) {
            self.journal(msg!("service.aucun_tableau"), Niveau::Erreur);
        }
        Ok(Resultat::Adresse(trouves.first().copied()))
    }

    // ------------------------------------------- modules à travers le COTAP-I
    /// Écrit au journal et dans `modules-lus.txt` (à côté de Palinc.log) : les
    /// valeurs lues restent disponibles après la fermeture.
    fn noter(&self, m: Msg, niveau: Niveau) {
        self.journal(m.clone(), niveau);
        let nom = if self.cfg.fabrique.simulateur() { "modules-lus-simulateur.txt" } else { "modules-lus.txt" };
        let chemin = self.cfg.chemin_protocole.with_file_name(nom);
        let quand = (self.cfg.heure)();
        let ligne = format!("{} {}  {m}\r\n", quand.date_courte(), quand.heure_texte());
        let ecrit = chemin.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| {
            std::fs::OpenOptions::new().create(true).append(true).open(&chemin)?.write_all(ligne.as_bytes())
        });
        if let Err(e) = ecrit {
            self.journal(
                msg!("assistant.ecriture_impossible", chemin = chemin.display().to_string(), erreur = e.to_string()),
                Niveau::Erreur,
            );
        }
    }

    fn modules_cotapi(&mut self) -> Result<&mut ModulesCotapi, Echec> {
        match &mut self.connexion {
            Some(Connexion::ModulesCotapi(m)) => Ok(m),
            _ => Err(Echec::Message(msg!("assistant.pas_connecte"))),
        }
    }

    /// À l'ouverture : le contrôleur répond-il (S3) ? BREAK seulement s'il est
    /// muet. Un silence n'empêche pas d'essayer la suite.
    fn preparer_cotapi(&mut self) -> Result<(), Echec> {
        (self.fiches, self.lu, self.attente, self.calibre) = (None, None, None, None);
        self.journal(msg!("modcot.mode"), Niveau::Info);
        let m = self.modules_cotapi()?;
        let adresse = format!("{:03}", m.cotapi);
        let (reponse, brut) = m.tester_controleur()?;
        let ok = |r: String| msg!("modcot.controleur_ok", adresse = adresse.clone(), reponse = r);
        match reponse {
            Some(r) => {
                // Palinc_Test envoie toujours un BREAK ici. Inutile si le
                // contrôleur répond, et l'adaptateur CH340 le refuse (24.12.2026).
                self.noter(ok(r), Niveau::Ok);
                return Ok(());
            }
            None if brut.is_empty() => self.noter(msg!("modcot.controleur_muet", adresse = adresse.clone()), Niveau::Erreur),
            None => self.noter(msg!("modcot.controleur_illisible", adresse = adresse.clone(), octets = hexa(&brut)), Niveau::Erreur),
        }
        match self.modules_cotapi()?.redemarrer_controleur() {
            Ok(()) => self.journal(msg!("modcot.break"), Niveau::Info),
            Err(e) => self.journal(msg!("modcot.break_refuse", erreur = e.to_string()), Niveau::Alerte),
        }
        // un port perdu pendant le BREAK échoue ici et ferme la liaison
        if let Some(r) = self.modules_cotapi()?.tester_controleur()?.0 {
            self.noter(ok(r), Niveau::Ok);
        }
        Ok(())
    }

    fn lire_adresses(
        &mut self,
        adresses: impl Iterator<Item = u8>,
        fiches: &mut Vec<Fiche>,
    ) -> Result<(), Echec> {
        let partage = Arc::clone(&self.partage);
        for a in adresses {
            if partage.arret.load(Ordering::Acquire) {
                break;
            }
            partage.sortie.progression(Some(a));
            match self.modules_cotapi()?.lire_module(a)? {
                Ok(fiche) => {
                    self.noter(fiche.message(), Niveau::Ok);
                    fiches.push(fiche);
                }
                Err(r) => {
                    // une adresse vide n'est signalée que si un module y est attendu
                    if let Some(m) = r.probleme(a).filter(|_| a < ATTENDUES || r != Reponse::Rien) {
                        self.noter(m, Niveau::Alerte);
                    }
                }
            }
        }
        Ok(())
    }

    fn chercher_par_cotapi(&mut self) -> Result<Resultat, Echec> {
        self.journal(msg!("modcot.recherche"), Niveau::Info);
        let partage = Arc::clone(&self.partage);
        self.fiches = None;
        let mut fiches = Vec::new();
        self.lire_adresses(adresses_cherchees(), &mut fiches)?;
        // Aucun module : la liaison est en cause, inutile de tout parcourir.
        let manque = !fiches.is_empty() && fiches.len() < usize::from(ATTENDUES);
        if manque && !partage.arret.load(Ordering::Acquire) {
            self.noter(
                msg!("modcot.recherche_suite", nombre = fiches.len().to_string(), attendus = ATTENDUES.to_string()),
                Niveau::Alerte,
            );
            self.lire_adresses(autres_adresses(), &mut fiches)?;
        }
        partage.sortie.progression(None);
        let arretee = partage.arret.load(Ordering::Acquire);
        let lignes: Vec<LigneModule> = fiches.iter().map(Fiche::ligne).collect();
        self.fiches = (!arretee).then_some(fiches);
        let nombre = lignes.len().to_string();
        self.noter(
            if arretee {
                msg!("service.modules_recherche_arretee", nombre = nombre)
            } else {
                msg!("service.modules_recherche_terminee", nombre = nombre)
            },
            if lignes.is_empty() { Niveau::Alerte } else { Niveau::Ok },
        );
        if lignes.is_empty() && !arretee {
            let c = |m: Msg, n: Niveau| partage.journal(m, n);
            self.assistant.signaler(msg!("modcot.aucun_module"), &c);
        }
        let unique = (lignes.len() == 1).then(|| lignes[0].adresse);
        Ok(Resultat::Modules { lignes, unique, assistant: self.assistant.clone() })
    }

    fn chercher_modules(&mut self) -> Result<Resultat, Echec> {
        if matches!(self.connexion, Some(Connexion::ModulesCotapi(_))) {
            return self.chercher_par_cotapi();
        }
        let partage = Arc::clone(&self.partage);
        let Some(Connexion::Modules(bus)) = &mut self.connexion else {
            let c = |m: Msg, n: Niveau| partage.journal(m, n);
            let m = msg!("assistant.pas_connecte");
            self.assistant.signaler(m.clone(), &c);
            return Err(Echec::Message(m));
        };
        partage.journal(msg!("service.recherche_modules"), Niveau::Info);
        let arret = || partage.arret.load(Ordering::Acquire);
        let trouves = bus.chercher(0, 255, &arret, &mut |a| partage.sortie.progression(Some(a)));
        partage.sortie.progression(None);
        let trouves = trouves?;
        let mut lignes = Vec::new();
        for &(a, pos, t) in &trouves {
            partage.journal(
                msg!("service.module_trouve", adresse = format!("{a:03}"), position = pos.to_string(), description = decrire_type(t)),
                Niveau::Ok,
            );
            lignes.push(LigneModule::new(a, t, Some(pos)));
        }
        let arretee = arret();
        let nombre = trouves.len().to_string();
        partage.journal(
            if arretee {
                msg!("service.modules_recherche_arretee", nombre = nombre)
            } else {
                msg!("service.modules_recherche_terminee", nombre = nombre)
            },
            if trouves.is_empty() { Niveau::Alerte } else { Niveau::Ok },
        );
        if trouves.is_empty() && !arretee {
            let c = |m: Msg, n: Niveau| partage.journal(m, n);
            self.assistant.signaler(msg!("service.aucun_module"), &c);
        }
        let unique = (trouves.len() == 1).then(|| trouves[0].0);
        Ok(Resultat::Modules { lignes, unique, assistant: self.assistant.clone() })
    }

    fn palinc(&mut self, action: Action, champs: &Champs) -> Result<Resultat, Echec> {
        if matches!(self.connexion, Some(Connexion::ModulesCotapi(_))) {
            return self.palinc_cotapi(action, champs);
        }
        let partage = Arc::clone(&self.partage);
        let consigner = |m: Msg, n: Niveau| partage.journal(m, n);
        if !self.cfg.fabrique.simulateur() && self.assistant.modifie_module(action, champs) {
            self.assistant.signaler(msg!("assistant.ecriture_bloquee"), &consigner);
            return Ok(Resultat::Palinc { assistant: self.assistant.clone(), maj: Box::default() });
        }
        if action == Action::Demarrer {
            match &self.connexion {
                Some(Connexion::Tableau(_)) => {
                    self.assistant.signaler(msg!("service.port_sur_tableau"), &consigner);
                    return Ok(Resultat::Palinc { assistant: self.assistant.clone(), maj: Box::default() });
                }
                None => {
                    self.assistant.signaler(msg!("service.port_non_ouvert"), &consigner);
                    return Ok(Resultat::Palinc { assistant: self.assistant.clone(), maj: Box::default() });
                }
                Some(Connexion::Modules(_) | Connexion::ModulesCotapi(_)) => {}
            }
        }
        let bus = match &mut self.connexion {
            Some(Connexion::Modules(b)) => Some(b),
            _ => None,
        };
        let ctx = Contexte { consigner: &consigner, chemin_protocole: &self.cfg.chemin_protocole, quand: (self.cfg.heure)() };
        let maj = self.assistant.executer(action, champs, bus, &ctx)?;
        Ok(Resultat::Palinc { assistant: self.assistant.clone(), maj: Box::new(maj) })
    }

    fn perte_liaison(&mut self) {
        if self.connexion.take().is_some() {
            self.prochain_maintien = None;
            self.journal(msg!("service.liaison_perdue"), Niveau::Erreur);
            self.partage.publier(|e| {
                e.connecte = false;
                e.cible = None;
                e.port = None;
            });
        }
    }

    // ----------------------------------------------------------- maintien
    fn planifier_maintien(&mut self) {
        let p = self.partage.parametres();
        self.prochain_maintien = (p.maintenir && matches!(self.connexion, Some(Connexion::Tableau(_)))).then(|| {
            let intervalle = if p.envoi_seul { INTERVALLE_RENVOI } else { INTERVALLE_MAINTIEN };
            self.cfg.horloge.maintenant() + intervalle
        });
    }

    fn verifier_maintien(&mut self) {
        if self.prochain_maintien.is_some_and(|t| self.cfg.horloge.maintenant() >= t) {
            self.maintien();
        }
    }

    /// Sans dialogue pendant 8 min, le tableau se met au neutre : en envoi
    /// seul, l'affichage est renvoyé ; en relecture, S0 chaque minute et
    /// renvoi si le tableau a redémarré (PF) ou s'est mis au neutre (TO).
    fn maintien(&mut self) {
        self.prochain_maintien = None;
        let p = self.partage.parametres();
        if !p.maintenir || !matches!(self.connexion, Some(Connexion::Tableau(_))) {
            return;
        }
        if self.partage.occupe.swap(true, Ordering::AcqRel) {
            self.planifier_maintien(); // une opération attend son tour
            return;
        }
        self.partage.publier(|e| e.occupe = true);
        if let Err(Echec::Io(e)) = self.maintenir(p) {
            self.journal(msg!("service.maintien_erreur", erreur = depuis_io(&e)), Niveau::Erreur);
            self.perte_liaison();
        }
        self.partage.occupe.store(false, Ordering::Release);
        self.partage.publier(|e| e.occupe = false);
        self.planifier_maintien();
    }

    fn maintenir(&mut self, p: Parametres) -> Result<(), Echec> {
        let trame = self.derniere_trame.clone();
        if p.envoi_seul {
            if let Some(trame) = trame {
                self.liaison()?.envoyer(&trame)?;
                self.journal(msg!("service.maintien_renvoi"), Niveau::Info);
            }
            return Ok(());
        }
        let r = self.liaison()?.questionner(p.adresse, "S0", ESSAIS_QUESTION)?;
        if r.brut.is_empty() {
            self.journal(msg!("service.maintien_silence"), Niveau::Alerte);
            return Ok(());
        }
        let c = r.reponses.first().and_then(|s| caractere_status(s, "S0"));
        if let (Some(c), Some(trame)) = (c, trame) {
            if s0_demande_renvoi(c) {
                // PF (redémarrage) ou TO (mise au neutre) : on renvoie le texte
                self.journal(msg!("service.maintien_s0", caractere = c.to_string()), Niveau::Alerte);
                self.liaison()?.envoyer(&trame)?;
            }
        }
        Ok(())
    }
}
