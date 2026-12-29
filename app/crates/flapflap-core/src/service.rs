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
//! - Un autre tableau que Sierre : aucune écriture dans un module, sur aucun
//!   chemin, simulateur compris (`ecrit_dans_un_module`, puis un second
//!   contrôle dans `ModulesCotapi` et `BusModules`).
//! - BINI et les envois de « Comme en gare » sont tenus (`Tenue`) même si
//!   « Maintenir l'affichage » est décoché.
//! - Un affichage envoyé à la main, ou laissé par le suivi, peut avoir une durée
//!   (`Compte`) : à l'échéance, le tableau passe au bleu ou à BINI (`Veille`).
//!   L'échéance passe avant le renvoi du maintien. Avec une durée choisie, le
//!   maintien n'entretient que ce qui a été envoyé sur cette liaison.
//!
//! Le service ne connaît pas Tauri : il parle à l'interface par le trait
//! `Sortie` et ouvre ses ports par le trait `Fabrique` (vrai port ou matériel
//! simulé). Les tests l'utilisent tel quel, avec l'horloge virtuelle.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use crate::bus_modules::{decrire_type, BusModules};
use crate::codes_relus::CodesRelus;
use crate::cotapi::*;
use crate::horloge::{HeureLocale, Horloge};
use crate::liaison::Liaison;
use crate::message::{depuis_io, Message as Msg, Param};
use crate::msg;
use crate::modules_cotapi::{adresses_cherchees, autres_adresses, Fiche, ModulesCotapi, Reponse, ATTENDUES, LIRE_TYPE};
use crate::palinc::{essai_position, Action, Assistant, Champs, Contexte, LigneModule, Maj};
use crate::panneau::{ObsoletesPerso, Panneau};
use crate::port::{lister_ports, Format, InfoPort, Port, PortSerie};
use crate::reglages::{DELAI_VERIF_MAX, DELAI_VERIF_MIN};
use crate::reparation::Sauvegarde;
use crate::simulateur::bus::{Bus, ModuleSimule};
use crate::simulateur::cotapi::Cotapi;
use crate::simulateur::modules_cotapi::CotapiModules;
use crate::simulateur::{Muet, PortSimule, Temoin};
use crate::{Journal, Niveau};

mod programmation;

/// Attente d'une réponse complète du COTAP-I.
const DELAI_REPONSE_TABLEAU: Duration = Duration::from_secs(1);
/// Recherche de l'adresse : délai court par adresse (~45 s pour 256).
const DELAI_RECHERCHE: Duration = Duration::from_millis(150);
/// Attente après le BREAK du bouton « Réinitialiser ».
const ATTENTE_APRES_REINIT: Duration = Duration::from_millis(300);
/// Pendant un compte, l'heure est relue au moins à ce rythme : sous Windows,
/// l'attente d'un fil ne compte pas le temps où le PC est en veille.
const RELECTURE_HEURE: Duration = Duration::from_secs(15);
/// Sans dialogue pendant ce temps, le contrôleur met le tableau au bleu
/// (PROTOCOLE.md, bit TO de S0).
const MISE_AU_BLEU: Duration = Duration::from_secs(8 * 60);
/// Reprise du maintien : au plus tard ce temps avant la mise au bleu.
const MARGE_BLEU: Duration = Duration::from_secs(30);
/// Heure de fin annoncée : écart toléré avec l'horloge du PC.
const ECART_HEURE_MS: i64 = 1000;
/// Échéance passée, mais une opération attend son tour : la laisser entrer.
const CEDER: Duration = Duration::from_millis(50);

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
    /// Fin de l'affichage et ce qui suit ; absent sans durée en cours ni veille.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub veille: Option<EtatVeille>,
}

/// Ce que montre le tableau, une fois la durée de l'affichage écoulée.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Veille {
    #[default]
    Bleu,
    Bini,
}

/// Durée de l'affichage, vue par l'interface.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "etat", rename_all = "snake_case")]
pub enum EtatVeille {
    /// `fin` : millisecondes depuis 1970. `ensuite` : ce qui suivra vraiment ;
    /// `raison` : pourquoi pas BINI, s'il est demandé.
    Compte { fin: i64, ensuite: Veille, raison: Option<Msg> },
    /// Durée écoulée, jusqu'au prochain envoi ou à la déconnexion.
    EnVeille { montre: Veille, raison: Option<Msg> },
}

/// Réglages de l'interface utiles au fil série, transmis dès qu'ils changent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct Parametres {
    pub envoi_seul: bool,
    pub maintenir: bool,
    pub adresse: u8,
    /// Durée de l'affichage en minutes (préférence `affichage.duree_min`) ;
    /// 0 : sans limite. Sans effet si `maintenir` est faux : le contrôleur décide.
    #[serde(default)]
    pub duree_min: u16,
    /// Ce qui suit (préférence `affichage.veille`).
    #[serde(default)]
    pub veille: Veille,
    /// « Vérifier après » : secondes avant de relire ce que montre le tableau
    /// après BINI, le bleu ou un train du suivi. `None` : pas de relecture.
    #[serde(default)]
    pub verification: Option<u32>,
}

impl Default for Parametres {
    fn default() -> Self {
        Parametres { envoi_seul: true, maintenir: true, adresse: ADRESSE_DEFAUT, duree_min: 0, veille: Veille::Bleu, verification: None }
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

/// Ce qui vient de partir vers le tableau.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GenreEnvoi {
    Affichage,
    Bini,
    Bleu,
}

/// Dernier envoi : la référence à laquelle comparer une relecture.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Envoi {
    pub genre: GenreEnvoi,
    /// Envoyé par « Comme en gare », pas par l'utilisateur.
    pub suivi: bool,
    pub positions: Vec<i32>,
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
    /// Un affichage est parti (pas les renvois du maintien).
    fn envoye(&self, _envoi: &Envoi) {}
}

/// Ouverture des ports : vrais ports série, ou matériel simulé.
pub trait Fabrique: Send + Sync {
    fn lister(&self) -> Result<Vec<InfoPort>, String>;
    fn ouvrir(&self, nom: &str, format: Format, cible: Cible) -> Result<Box<dyn Port>, String>;
    fn simulateur(&self) -> bool {
        false
    }
    /// Un autre tableau est choisi : le matériel simulé le devient.
    fn changer_panneau(&self, _panneau: &Panneau) {}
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

/// Matériel simulé du mode `--simulateur` : un COTAP-I (adresse 020) et les
/// modules du tableau choisi, à partir de l'adresse 0, dans l'ordre du message.
/// Il ne répond qu'à la bonne vitesse et au bon format.
pub struct FabriqueSimulee {
    pub horloge: Arc<dyn Horloge>,
    pub cotapi: Temoin<Cotapi>,
    pub bus: Temoin<Bus>,
}

pub const PORT_SIMULE: &str = "COM-SIM";

impl FabriqueSimulee {
    /// Tableau de Sierre.
    pub fn new(horloge: Arc<dyn Horloge>) -> Self {
        Self::pour(horloge, Panneau::sierre())
    }

    pub fn pour(horloge: Arc<dyn Horloge>, panneau: &Panneau) -> Self {
        let (cotapi, bus) = materiel_simule(panneau);
        FabriqueSimulee { horloge, cotapi: Temoin::new(cotapi), bus: Temoin::new(bus) }
    }
}

fn materiel_simule(panneau: &Panneau) -> (Cotapi, Bus) {
    let modules = panneau.modules.iter().map(|m| {
        // types lus sur le tableau de référence : Retard y répond 01, pas le
        // type 41 prévu par sa largeur
        let type_module = if panneau.est_sierre() && m.cle == "retard" { 0x01 } else { m.type_simule() };
        let i = m.rang as u8;
        (i, ModuleSimule::new(m.neutre() as u8, type_module, [0, 0, 0x4E, 0x21 + i]))
    });
    let bus = Bus::new(modules);
    if !panneau.est_sierre() {
        return (Cotapi::pour(panneau, ADRESSE_DEFAUT, 1), bus);
    }
    // --simulateur répond comme le vrai tableau (2 faces, la 2e absente)
    let mut cotapi = Cotapi::new(ADRESSE_DEFAUT, 2);
    cotapi.comme_sierre = true;
    (cotapi, bus)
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

    fn changer_panneau(&self, panneau: &Panneau) {
        let (cotapi, bus) = materiel_simule(panneau);
        *self.cotapi.appareil() = cotapi;
        *self.bus.appareil() = bus;
    }
}

/// Opérations exécutées par le fil série.
#[derive(Debug)]
pub enum Operation {
    Connecter(ParametresConnexion),
    Deconnecter,
    Afficher { positions: Vec<i32>, verifier: bool, delai: u32 },
    Effacer,
    /// « Ne montez pas » : les palettes viennent du tableau choisi.
    Bini,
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
            Operation::Bini => msg!("operation.bini"),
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

    /// Commande qui change l'affichage ou coupe la liaison : elle l'emporte sur
    /// un envoi automatique décidé avant elle. Se connecter n'en est pas une :
    /// « Comme en gare », commencé sans tableau, envoie alors son train.
    fn touche_affichage(&self) -> bool {
        match self {
            Operation::Deconnecter
            | Operation::Afficher { .. }
            | Operation::Effacer
            | Operation::Bini
            | Operation::Reinitialiser => true,
            Operation::Connecter(_)
            | Operation::LireEtat
            | Operation::ChercherTableau
            | Operation::ChercherModules
            | Operation::Palinc { .. } => false,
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

/// Trame d'affichage d'une composition de Sierre : (lisible, hexa).
pub fn composer(positions: &[i32], adresse: u8) -> Result<(String, String), Msg> {
    composer_pour(Panneau::sierre(), positions, adresse)
}

/// Trame d'affichage d'une composition d'un tableau donné : (lisible, hexa).
pub fn composer_pour(panneau: &Panneau, positions: &[i32], adresse: u8) -> Result<(String, String), Msg> {
    let trame = panneau.message(adresse, positions)?;
    Ok((lisible(&trame), hexa(&trame)))
}

/// Cette action peut-elle écrire dans la mémoire d'un module, ou ne sert-elle
/// qu'à le calibrer ? Refusée hors Sierre. Sans `_` : une action ajoutée oblige
/// à décider ici.
fn ecrit_dans_un_module(action: Action) -> bool {
    match action {
        Action::Demarrer
        | Action::Precedent
        | Action::Redemarrer
        | Action::Lire
        | Action::LireBrut
        | Action::Sauvegarder
        | Action::Aller
        | Action::Tourner
        | Action::Tester
        | Action::Protocoler
        | Action::NePasProtocoler => false,
        Action::Suivant
        | Action::Reparer
        | Action::Restaurer
        | Action::TableCalculee
        | Action::Zero
        | Action::Pas
        | Action::Pulse1
        | Action::Pulse2 => true,
    }
}

/// Affichage tenu même si « Maintenir l'affichage » est décoché.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tenue {
    /// Le réglage décide.
    Aucune,
    /// BINI, manuel ou du suivi : jusqu'au prochain envoi ou à la déconnexion.
    Bini,
    /// Envoi de « Comme en gare » : jusqu'à l'arrêt du suivi.
    Suivi,
}

enum Message {
    Operation { op: Operation, suivi: bool, reponse: mpsc::Sender<Result<Resultat, Msg>> },
    Panneau(Arc<Panneau>, mpsc::Sender<Result<(), Msg>>),
    LibererSuivi,
    /// Réglages changés : ce qui repart de maintenant. `recoche` : « Maintenir »
    /// vient d'être coché.
    Replanifier { maintien: bool, compte: bool, recoche: bool },
    /// Palettes obsolètes changées : BINI devient possible, ou ne l'est plus.
    ActualiserVeille,
    Tic(mpsc::Sender<()>),
}

/// Durée de l'affichage en cours.
#[derive(Clone, Copy, Debug)]
struct Compte {
    fin: Duration,
    /// La même échéance, pour l'interface (millisecondes depuis 1970).
    fin_ms: i64,
    /// Où l'affichage a été envoyé : la veille part à la même adresse.
    adresse: u8,
}

struct Partage {
    occupe: AtomicBool,
    arret: AtomicBool,
    verbeux: Arc<AtomicBool>,
    parametres: Mutex<Parametres>,
    etat: Mutex<EtatService>,
    sortie: Arc<dyn Sortie>,
    fabrique: Arc<dyn Fabrique>,
    panneau: Mutex<Arc<Panneau>>,
    /// Tableau enregistré introuvable : rien ne part avant un nouveau choix.
    blocage: Mutex<Option<Msg>>,
    /// Dispositions supposées et acceptées ([`Panneau::cle_ordre`]).
    ordres_confirmes: Mutex<BTreeSet<String>>,
    /// Tableaux importés, choisis depuis le démarrage : leurs textes ont pu
    /// passer au journal.
    utilises: Mutex<Vec<Arc<Panneau>>>,
    /// Palettes rendues obsolètes ou valables à la main, par tableau. Verrou
    /// toujours pris avant celui de `panneau`, jamais par le fil série.
    obsoletes: Mutex<BTreeMap<String, ObsoletesPerso>>,
    /// Augmente à chaque commande manuelle qui touche l'affichage ou coupe la
    /// liaison, et avant une mise à jour de l'application.
    jeton: AtomicU64,
    /// Tenu pendant un envoi du suivi : une commande manuelle l'attend.
    envoi_suivi: Mutex<()>,
    /// Tenu par le fil série pendant un maintien ou l'envoi de la veille : une
    /// commande manuelle l'attend aussi.
    entretien: Mutex<()>,
}

/// Le tableau avec les choix enregistrés pour lui, et la raison de chaque choix
/// ignoré. Sans choix, le même tableau.
fn avec_obsoletes(mut panneau: Arc<Panneau>, choix: &BTreeMap<String, ObsoletesPerso>) -> (Arc<Panneau>, Vec<Msg>) {
    let ignores = match choix.get(&panneau.id) {
        Some(c) if !c.is_empty() => Arc::make_mut(&mut panneau).appliquer_obsoletes(c),
        _ => Vec::new(),
    };
    (panneau, ignores)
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

    fn panneau(&self) -> Arc<Panneau> {
        Arc::clone(&verrou(&self.panneau))
    }

    fn ordre_accepte(&self, p: &Panneau) -> bool {
        p.ordre_sur() || verrou(&self.ordres_confirmes).contains(&p.cle_ordre())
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
            panneau: Mutex::new(Arc::clone(Panneau::sierre())),
            blocage: Mutex::new(None),
            ordres_confirmes: Mutex::new(BTreeSet::new()),
            utilises: Mutex::new(Vec::new()),
            obsoletes: Mutex::new(BTreeMap::new()),
            jeton: AtomicU64::new(0),
            envoi_suivi: Mutex::new(()),
            entretien: Mutex::new(()),
        });
        let (tx, rx) = mpsc::channel();
        let mut fil = Fil {
            cfg,
            partage: Arc::clone(&partage),
            connexion: None,
            derniere_trame: None,
            envoyees: None,
            codes_relus: CodesRelus::default(),
            tenue: Tenue::Aucune,
            prochain_maintien: None,
            relecture: None,
            montre: None,
            dialogue: None,
            suivi_en_route: false,
            compte: None,
            en_veille: None,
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
    /// cours ; une erreur est déjà écrite au journal. Un envoi du suivi, du
    /// maintien ou de la veille est attendu : il ne fait jamais refuser une
    /// commande manuelle.
    pub fn executer(&self, op: Operation) -> Result<Resultat, Msg> {
        let p = &self.partage;
        if op.touche_affichage() {
            p.jeton.fetch_add(1, Ordering::AcqRel);
        }
        drop(verrou(&p.envoi_suivi));
        // un maintien ou une veille en cours finit d'abord, et le suivant ne passe
        // pas devant
        let occupe = {
            let _entretien = verrou(&p.entretien);
            p.occupe.swap(true, Ordering::AcqRel)
        };
        if occupe {
            let m = if matches!(op, Operation::Deconnecter) {
                p.arret.store(true, Ordering::Release);
                msg!("service.attendre_fin")
            } else {
                msg!("service.occupe")
            };
            p.journal(m.clone(), Niveau::Alerte);
            return Err(m);
        }
        self.transmettre(op, false)
    }

    /// Envoie l'opération au fil et attend ; `occupe` est déjà pris.
    fn transmettre(&self, op: Operation, suivi: bool) -> Result<Resultat, Msg> {
        let p = &self.partage;
        let recherche = op.recherche();
        if recherche.is_some() {
            p.arret.store(false, Ordering::Release);
        }
        p.publier(|e| {
            e.occupe = true;
            e.recherche = recherche;
        });
        let (tx, rx) = mpsc::channel();
        if self.tx.send(Message::Operation { op, suivi, reponse: tx }).is_err() {
            return Err(msg!("service.fil_arrete"));
        }
        rx.recv().unwrap_or_else(|_| Err(msg!("service.fil_s_est_arrete")))
    }

    // ------------------------------------------------------- « Comme en gare »
    /// À prendre au démarrage du suivi, et à rendre à chaque `executer_suivi`.
    pub fn jeton(&self) -> u64 {
        self.partage.jeton.load(Ordering::Acquire)
    }

    /// Envoi automatique (`Afficher`, `Effacer`, `Bini`). Refusé par
    /// `gare.arrete_manuel` si une commande manuelle est passée depuis `jeton`,
    /// par `service.occupe` (sans ligne au journal) si une opération est en
    /// cours : réessayer au passage suivant.
    pub fn executer_suivi(&self, op: Operation, jeton: u64) -> Result<Resultat, Msg> {
        if !matches!(op, Operation::Afficher { .. } | Operation::Effacer | Operation::Bini) {
            return Err(msg!("commande.resultat_inattendu", resultat = format!("{op:?}")));
        }
        let p = &self.partage;
        let _envoi = verrou(&p.envoi_suivi);
        if self.jeton() != jeton {
            return Err(msg!("gare.arrete_manuel"));
        }
        if p.occupe.swap(true, Ordering::AcqRel) {
            return Err(msg!("service.occupe"));
        }
        self.transmettre(op, true)
    }

    /// Le suivi s'arrête : son dernier envoi suit de nouveau « Maintenir
    /// l'affichage », et sa durée part de maintenant. Un BINI reste tenu. S'il
    /// n'a rien envoyé, le compte en cours continue.
    pub fn liberer_suivi(&self) {
        let _ = self.tx.send(Message::LibererSuivi);
    }

    // ------------------------------------------------------- tableau choisi
    pub fn panneau(&self) -> Arc<Panneau> {
        self.partage.panneau()
    }

    /// Change de tableau. Refusé si le port est ouvert ou pendant une opération.
    /// Efface tout ce qui vient de l'ancien : dernière trame, maintien, modules
    /// lus, écriture en attente ; au simulateur, change le matériel simulé.
    pub fn choisir_panneau(&self, panneau: Arc<Panneau>) -> Result<(), Msg> {
        self.choisir_panneau_apres(panneau, || Ok(()))
    }

    /// `enregistrer` passe avant tout changement, une fois le choix permis : s'il
    /// échoue, rien ne change. Le tableau courant et celui du fichier ne
    /// diffèrent donc jamais, et le lancement suivant montre le même.
    pub fn choisir_panneau_apres(&self, panneau: Arc<Panneau>, enregistrer: impl FnOnce() -> Result<(), Msg>) -> Result<(), Msg> {
        let p = &self.partage;
        drop(verrou(&p.envoi_suivi));
        if self.etat().connecte {
            return Err(msg!("panneau.deconnecter_dabord"));
        }
        if p.occupe.swap(true, Ordering::AcqRel) {
            return Err(msg!("service.occupe"));
        }
        if let Err(raison) = enregistrer() {
            p.occupe.store(false, Ordering::Release);
            return Err(raison);
        }
        p.jeton.fetch_add(1, Ordering::AcqRel);
        // tenu jusqu'au bout : une palette changée entre-temps serait perdue
        let choix = verrou(&p.obsoletes);
        let (panneau, ignores) = avec_obsoletes(panneau, &choix);
        let (tx, rx) = mpsc::channel();
        if self.tx.send(Message::Panneau(panneau, tx)).is_err() {
            return Err(msg!("service.fil_arrete"));
        }
        rx.recv().unwrap_or_else(|_| Err(msg!("service.fil_s_est_arrete")))?;
        for raison in ignores {
            p.journal(raison, Niveau::Alerte);
        }
        Ok(())
    }

    /// Choix enregistrés (`panneau.obsoletes_perso`), au démarrage : appliqués
    /// au tableau courant, puis à chaque tableau choisi. Rend la raison de
    /// chaque choix ignoré.
    pub fn obsoletes_enregistrees(&self, choix: BTreeMap<String, ObsoletesPerso>) -> Vec<Msg> {
        let mut garde = verrou(&self.partage.obsoletes);
        *garde = choix;
        let mut panneau = verrou(&self.partage.panneau);
        let (nouveau, ignores) = avec_obsoletes(Arc::clone(&panneau), &garde);
        *panneau = nouveau;
        ignores
    }

    /// Un tableau pas encore choisi, avec les choix de l'utilisateur (aperçu).
    pub fn avec_obsoletes(&self, panneau: Arc<Panneau>) -> Arc<Panneau> {
        // les choix ignorés sont signalés quand le tableau est choisi
        avec_obsoletes(panneau, &verrou(&self.partage.obsoletes)).0
    }

    /// Rend une palette du tableau courant obsolète, valable, ou à son état
    /// d'origine (`None`). Connecté ou non ; rien n'est envoyé, le suivi
    /// continue, et un BINI déjà affiché reste tenu.
    pub fn definir_obsolete(&self, module: &str, position: usize, obsolete: Option<bool>) -> Result<(), Msg> {
        self.changer_obsoletes(|p| p.definir_obsolete(module, position, obsolete))
    }

    /// Toutes les palettes du tableau courant à leur état d'origine.
    pub fn retablir_obsoletes(&self) -> Result<(), Msg> {
        self.changer_obsoletes(|p| {
            p.retablir_obsoletes();
            Ok(())
        })
    }

    fn changer_obsoletes(&self, changer: impl FnOnce(&mut Panneau) -> Result<(), Msg>) -> Result<(), Msg> {
        if let Some(raison) = self.blocage() {
            return Err(raison); // le tableau courant n'est pas celui de l'utilisateur
        }
        let mut choix = verrou(&self.partage.obsoletes);
        let mut panneau = verrou(&self.partage.panneau);
        changer(Arc::make_mut(&mut panneau))?;
        choix.insert(panneau.id.clone(), panneau.obsoletes_perso());
        let _ = self.tx.send(Message::ActualiserVeille);
        Ok(())
    }

    /// Le tableau enregistré n'existe plus : toute opération rend `raison`
    /// jusqu'au prochain `choisir_panneau`.
    pub fn bloquer(&self, raison: Msg) {
        *verrou(&self.partage.blocage) = Some(raison);
    }

    pub fn blocage(&self) -> Option<Msg> {
        verrou(&self.partage.blocage).clone()
    }

    /// Accepte l'ordre et le nombre de palettes supposés du tableau courant.
    pub fn confirmer_ordre(&self) {
        let cle = self.panneau().cle_ordre();
        verrou(&self.partage.ordres_confirmes).insert(cle);
    }

    /// Dispositions déjà acceptées (`panneau.ordres_confirmes`), au démarrage.
    pub fn ordres_confirmes(&self, cles: impl IntoIterator<Item = String>) {
        verrou(&self.partage.ordres_confirmes).extend(cles);
    }

    /// Une ligne du journal qui ne vient pas du fil série.
    pub fn consigner(&self, message: Msg, niveau: Niveau) {
        self.partage.journal(message, niveau);
    }

    /// Tableaux importés, choisis depuis le démarrage (diagnostic).
    pub fn tableaux_utilises(&self) -> Vec<Arc<Panneau>> {
        verrou(&self.partage.utilises).clone()
    }

    /// L'ordre et le nombre de palettes du tableau courant sont sûrs ou acceptés.
    pub fn ordre_accepte(&self) -> bool {
        self.est_confirme(&self.panneau())
    }

    pub fn est_confirme(&self, panneau: &Panneau) -> bool {
        self.partage.ordre_accepte(panneau)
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
        // tableau déconnecté : le suivi, en aperçu, s'arrête aussi
        self.partage.jeton.fetch_add(1, Ordering::AcqRel);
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

    /// Réglages de l'interface (liaison, maintien, adresse, durée, veille) : le
    /// maintien est replanifié, une durée changée repart de maintenant.
    pub fn parametres(&self, p: Parametres) {
        let ancien = std::mem::replace(&mut *verrou(&self.partage.parametres), p);
        let maintien = ancien.envoi_seul != p.envoi_seul || ancien.maintenir != p.maintenir;
        let compte = ancien.maintenir != p.maintenir || ancien.duree_min != p.duree_min;
        if maintien || compte || ancien.veille != p.veille {
            let recoche = p.maintenir && !ancien.maintenir;
            let _ = self.tx.send(Message::Replanifier { maintien, compte, recoche });
        }
    }

    /// Adresse des prochaines trames.
    pub fn adresse(&self) -> u8 {
        self.partage.parametres().adresse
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

    /// Fait vérifier les échéances maintenant (tests, horloge virtuelle).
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
    /// Positions du dernier envoi de cette liaison, et son adresse : ce que R3
    /// doit rendre.
    envoyees: Option<(Vec<i32>, u8)>,
    /// Codes appris de ce tableau ; gardés à la déconnexion.
    codes_relus: CodesRelus,
    /// Pourquoi `derniere_trame` est renvoyée sans tenir compte du réglage.
    tenue: Tenue,
    prochain_maintien: Option<Duration>,
    /// Quand relire le dernier envoi, et à quelle adresse. Un nouvel envoi la
    /// remplace ; en attendant, le port et les boutons restent libres.
    relecture: Option<(Duration, u8)>,
    /// Dernier envoi de cette liaison, et son adresse ; `None` : rien, ce que
    /// montre le tableau vient d'avant.
    montre: Option<(GenreEnvoi, u8)>,
    /// Dernier dialogue avec le tableau qui a reçu `derniere_trame`, et son
    /// adresse : au-delà de 8 minutes, l'affichage a pu disparaître. Gardé à la
    /// déconnexion, que le contrôleur ne voit pas.
    dialogue: Option<(Duration, u8)>,
    /// « Comme en gare » a envoyé ce que montre le tableau : il décide.
    suivi_en_route: bool,
    compte: Option<Compte>,
    /// Durée écoulée : ce que montre le tableau, et pourquoi pas BINI.
    en_veille: Option<(Veille, Option<Msg>)>,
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
            let message = match self.delai_echeance() {
                Some(attente) => {
                    match rx.recv_timeout(attente) {
                        Ok(m) => m,
                        Err(RecvTimeoutError::Timeout) => {
                            self.verifier_echeances();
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
                Message::Operation { op, suivi, reponse } => {
                    let r = self.operation(op, suivi);
                    let veille = self.etat_veille();
                    self.partage.occupe.store(false, Ordering::Release);
                    self.partage.publier(|e| {
                        e.occupe = false;
                        e.recherche = None;
                        e.veille = veille;
                    });
                    let _ = reponse.send(r);
                }
                Message::Panneau(panneau, reponse) => {
                    let r = self.changer_panneau(panneau);
                    self.partage.occupe.store(false, Ordering::Release);
                    let _ = reponse.send(r);
                }
                Message::LibererSuivi => {
                    if self.tenue == Tenue::Suivi {
                        self.tenue = Tenue::Aucune;
                        self.planifier_maintien();
                    }
                    // déjà faux : le compte d'un envoi à la main court, arrêté ou
                    // non par le suivi
                    if std::mem::take(&mut self.suivi_en_route) {
                        self.relancer_compte();
                        self.publier_veille();
                    }
                }
                Message::Replanifier { maintien, compte, recoche } => {
                    if recoche {
                        self.oublier_affichage_disparu();
                    }
                    if maintien {
                        self.planifier_maintien();
                    }
                    if recoche {
                        self.avancer_maintien();
                    }
                    if compte {
                        self.relancer_compte();
                        self.ajuster_maintien();
                    }
                    self.publier_veille();
                }
                Message::ActualiserVeille => self.publier_veille(),
                Message::Tic(reponse) => {
                    self.verifier_echeances();
                    let _ = reponse.send(());
                }
            }
        }
    }

    fn journal(&self, message: Msg, niveau: Niveau) {
        self.partage.journal(message, niveau);
    }

    fn changer_panneau(&mut self, panneau: Arc<Panneau>) -> Result<(), Msg> {
        if self.connexion.is_some() {
            return Err(msg!("panneau.deconnecter_dabord")); // connecté entre-temps
        }
        (self.derniere_trame, self.dialogue) = (None, None);
        self.tenue = Tenue::Aucune;
        self.prochain_maintien = None;
        (self.fiches, self.lu, self.attente, self.calibre) = (None, None, None, None);
        self.codes_relus = CodesRelus::default(); // ceux d'un autre contrôleur
        self.assistant = Assistant::default();
        self.cfg.fabrique.changer_panneau(&panneau);
        self.journal(msg!("service.panneau_choisi", panneau = panneau.nom()), Niveau::Info);
        if !panneau.est_sierre() {
            let mut utilises = verrou(&self.partage.utilises);
            let textes = |p: &Panneau| p.modules.iter().map(|m| m.textes.clone()).collect::<Vec<_>>();
            if panneau.textes_connus() && !utilises.iter().any(|p| textes(p) == textes(&panneau)) {
                utilises.push(Arc::clone(&panneau));
            }
        }
        *verrou(&self.partage.panneau) = panneau;
        // une seconde fois : « Comme en gare » démarré depuis la première suivrait
        // la gare de l'ancien tableau
        self.partage.jeton.fetch_add(1, Ordering::AcqRel);
        *verrou(&self.partage.blocage) = None;
        Ok(())
    }

    fn operation(&mut self, op: Operation, suivi: bool) -> Result<Resultat, Msg> {
        let nom = op.nom();
        match self.executer(op, suivi) {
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

    fn executer(&mut self, op: Operation, suivi: bool) -> Result<Resultat, Echec> {
        let blocage = verrou(&self.partage.blocage).clone();
        if let Some(raison) = blocage.filter(|_| !matches!(op, Operation::Deconnecter)) {
            return Err(self.erreur(raison));
        }
        let adresse = self.partage.parametres().adresse;
        match op {
            Operation::Connecter(p) => self.connecter(p),
            Operation::Deconnecter => {
                self.prochain_maintien = None;
                self.relacher();
                self.connexion = None; // ferme le port
                self.partage.publier(|e| {
                    e.connecte = false;
                    e.cible = None;
                    e.port = None;
                    e.veille = None;
                });
                self.journal(msg!("service.deconnecte"), Niveau::Info);
                Ok(Resultat::Rien)
            }
            Operation::Afficher { positions, verifier, delai } => self.afficher(positions, verifier, delai, suivi),
            Operation::Effacer => self.effacer(adresse, suivi),
            Operation::Bini => self.bini(adresse, suivi),
            Operation::LireEtat => {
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
        let panneau = self.partage.panneau();
        let connexion = match p.cible {
            Cible::Tableau => Liaison::new(ouvert, h, DELAI_REPONSE_TABLEAU, v, octets, p.rts_emission).map(|mut l| {
                (l.modules, l.une_face) = (panneau.modules.len(), panneau.une_face());
                Connexion::Tableau(l)
            }),
            Cible::Modules => BusModules::new(ouvert, h, v, octets, p.rts_emission).map(|mut b| {
                b.ecritures = panneau.est_sierre();
                Connexion::Modules(b)
            }),
            // RTS levé en permanence sur ce chemin, comme Palinc_Test
            Cible::ModulesCotapi => Liaison::new(ouvert, h, DELAI_REPONSE_TABLEAU, v, octets, false)
                .map(|l| Connexion::ModulesCotapi(ModulesCotapi::pour(&panneau, l, self.partage.parametres().adresse))),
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
        if param.maintenir && param.duree_min > 0 {
            self.derniere_trame = None; // plus de compte : elle ne revient pas, même « Sans limite »
        }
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
        let mut r = self.liaison()?.questionner(adresse, questions, ESSAIS_QUESTION)?;
        if r.brut.is_empty() {
            self.journal(msg!("service.pas_de_reponse", adresse = format!("{adresse:03}")), Niveau::Erreur);
            return Ok(None);
        }
        if !self.affichage_disparu() {
            self.noter_dialogue(adresse); // après 8 minutes de silence, une réponse ne prouve plus rien
        }
        let q = decouper_questions(questions);
        let panneau = self.partage.panneau();
        self.traduire_codes(&panneau, adresse, &q, &mut r.reponses);
        for ligne in panneau.formater_reponses(&q, &r.reponses) {
            // niveau choisi sur le texte français de référence, comme avant les codes ;
            // « ! » en tête de ligne : ailleurs, c'est le code de la palette 0
            let texte = ligne.to_string();
            let alerte = texte.trim_start().starts_with('!') || texte.contains("IGNORÉ") || texte.to_lowercase().contains("erreur");
            self.journal(ligne, if alerte { Niveau::Alerte } else { Niveau::Info });
        }
        let mut alertes = alertes_etat(&q, &r.reponses);
        alertes.extend(alerte_configuration(&panneau, &q, &r.reponses));
        for a in &alertes {
            self.journal(msg!("service.alerte", alerte = a), Niveau::Erreur);
        }
        self.partage.sortie.alertes(&alertes);
        if let Some(i) = q.iter().position(|x| x == "R2") {
            if let Some(rep) = r.reponses.get(i) {
                let lignes = panneau.lignes_relues(rep, "R2");
                let positions = lignes.first().and_then(|l| panneau.positions_depuis_codes(l));
                self.partage.sortie.relu(positions.as_deref());
            }
        }
        Ok(Some(r.reponses))
    }

    /// Apprend de R3 les codes que le contrôleur rend autrement, puis les traduit
    /// dans R2 et R3. Rien ne s'apprend sans envoi sur cette liaison, ni en mode
    /// TEST, où le contrôleur ignore ce qu'il reçoit.
    fn traduire_codes(&mut self, panneau: &Panneau, adresse: u8, questions: &[String], reponses: &mut [String]) {
        let place = |q: &str| questions.iter().position(|x| x == q).filter(|&i| i < reponses.len());
        let (r2, r3) = (place("R2"), place("R3"));
        let test = place("S0").and_then(|i| caractere_status(&reponses[i], "S0")).is_some_and(s0_mode_test);
        let envoyees = self.envoyees.as_ref().filter(|(_, a)| *a == adresse).map(|(p, _)| p.as_slice());
        if let (Some(i), Some(envoyees), false) = (r3, envoyees, test) {
            if let Some(ligne) = panneau.lignes_relues(&reponses[i], "R3").first() {
                match self.codes_relus.apprendre(panneau, envoyees, ligne) {
                    Ok(appris) => appris.into_iter().for_each(|m| self.partage.journal(m, Niveau::Info)),
                    Err(m) => self.partage.journal(m, Niveau::Alerte),
                }
            }
        }
        if self.codes_relus.est_vide() {
            return;
        }
        for (i, q) in [(r2, "R2"), (r3, "R3")] {
            if let Some(rep) = i.map(|i| &mut reponses[i]) {
                *rep = self.codes_relus.traduire(panneau, envoyees, &panneau.lignes_relues(rep, q));
            }
        }
    }

    /// Un ordre supposé peut mettre une palette au mauvais endroit : à accepter
    /// avant le premier envoi. « Mettre sur bleu » n'en dépend pas.
    fn verifier_ordre(&self, panneau: &Panneau) -> Result<(), Echec> {
        if self.partage.ordre_accepte(panneau) {
            Ok(())
        } else {
            Err(self.erreur(msg!("panneau.ordre_a_confirmer")))
        }
    }

    /// Mémorise un envoi : trame à maintenir, tenue, événement `envoye`. L'ancien
    /// affichage n'est plus là, son compte non plus.
    fn retenir(&mut self, trame: Vec<u8>, adresse: u8, genre: GenreEnvoi, suivi: bool, positions: Vec<i32>) {
        self.derniere_trame = Some(trame);
        self.envoyees = Some((positions.clone(), adresse));
        self.montre = Some((genre, adresse));
        self.dialogue = Some((self.cfg.horloge.maintenant(), adresse));
        self.suivi_en_route = suivi;
        self.relecture = None;
        (self.compte, self.en_veille) = (None, None);
        self.tenue = match genre {
            GenreEnvoi::Bini => Tenue::Bini,
            GenreEnvoi::Affichage | GenreEnvoi::Bleu if suivi => Tenue::Suivi,
            GenreEnvoi::Affichage | GenreEnvoi::Bleu => Tenue::Aucune,
        };
        self.partage.sortie.envoye(&Envoi { genre, suivi, positions });
    }

    /// Fin de liaison : un affichage tenu, ou dont la durée courait, n'est pas
    /// renvoyé à la reconnexion.
    fn relacher(&mut self) {
        let compte = self.compte.take().is_some();
        if std::mem::replace(&mut self.tenue, Tenue::Aucune) != Tenue::Aucune || compte {
            self.derniere_trame = None;
        }
        (self.montre, self.en_veille, self.relecture) = (None, None, None);
        self.envoyees = None;
    }

    /// « Vérifier après » pour un envoi qui ne retient pas le port en attendant.
    fn prevoir_relecture(&mut self, adresse: u8) {
        let p = self.partage.parametres();
        let Some(delai) = p.verification.filter(|_| !p.envoi_seul) else { return };
        let delai = delai.clamp(DELAI_VERIF_MIN, DELAI_VERIF_MAX);
        self.journal(msg!("service.verification", delai = delai.to_string()), Niveau::Info);
        self.relecture = Some((self.cfg.horloge.maintenant() + Duration::from_secs(delai as u64), adresse));
    }

    /// Relit le tableau et dit si toutes les palettes sont en place (R1). R3 sert
    /// à reconnaître les codes de R2 (`traduire_codes`).
    fn controler(&mut self, adresse: u8) -> Result<(), Echec> {
        let Some(reps) = self.questionner_journal(adresse, "S0R1R2R3")? else { return Ok(()) };
        if reps.len() >= 2 {
            let r1 = self.partage.panneau().lignes_relues(&reps[1], "R1");
            if r1.first().is_some_and(|l| l.chars().all(|c| c == '0')) {
                self.journal(msg!("service.palettes_en_place"), Niveau::Ok);
            } else {
                self.journal(msg!("service.palette_mal_placee"), Niveau::Alerte);
            }
        }
        Ok(())
    }

    fn afficher(&mut self, positions: Vec<i32>, verifier: bool, delai: u32, suivi: bool) -> Result<Resultat, Echec> {
        let param = self.partage.parametres();
        let adresse = param.adresse;
        let panneau = self.partage.panneau();
        let trame = panneau
            .message(adresse, &positions)
            .map_err(|e| self.erreur(msg!("service.affichage_impossible", erreur = e)))?;
        self.verifier_ordre(&panneau)?;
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
        self.retenir(trame, adresse, GenreEnvoi::Affichage, suivi, positions);
        self.publier_veille();
        if verifier && !envoi_seul {
            let delai = delai.clamp(DELAI_VERIF_MIN, DELAI_VERIF_MAX);
            self.journal(msg!("service.verification", delai = delai.to_string()), Niveau::Info);
            self.cfg.horloge.attendre(Duration::from_secs(delai as u64));
            self.controler(adresse)?;
        } else if suivi {
            self.prevoir_relecture(adresse);
        }
        self.planifier_maintien();
        self.relancer_compte();
        Ok(Resultat::Rien)
    }

    fn effacer(&mut self, adresse: u8, suivi: bool) -> Result<Resultat, Echec> {
        let panneau = self.partage.panneau();
        let positions = panneau.neutres();
        let trame = panneau.message(adresse, &positions).map_err(|e| self.erreur(e))?;
        self.liaison()?;
        if !self.partage.parametres().envoi_seul {
            self.questionner_journal(adresse, "M2S0")?;
        }
        self.liaison()?.envoyer(&trame)?;
        let ancienne = self.tenue;
        self.retenir(trame, adresse, GenreEnvoi::Bleu, suivi, positions);
        self.journal(msg!("service.neutre"), Niveau::Ok);
        self.prevoir_relecture(adresse);
        // seul, le bleu n'a pas besoin de maintien : c'est le repos du contrôleur
        if ancienne != self.tenue {
            self.planifier_maintien();
        } else {
            self.ajuster_maintien();
        }
        Ok(Resultat::Rien)
    }

    /// « Ne montez pas » : palettes `bini` du tableau, le reste au bleu. Reste
    /// affiché jusqu'au prochain envoi ou à la déconnexion (`Tenue::Bini`).
    fn bini(&mut self, adresse: u8, suivi: bool) -> Result<Resultat, Echec> {
        let panneau = self.partage.panneau();
        let positions = panneau
            .positions_bini()
            .ok_or_else(|| self.erreur(panneau.bini_obsolete().unwrap_or_else(|| msg!("service.bini_absent"))))?;
        let trame = panneau.message(adresse, &positions).map_err(|e| self.erreur(e))?;
        self.verifier_ordre(&panneau)?;
        self.liaison()?;
        if !self.partage.parametres().envoi_seul {
            self.questionner_journal(adresse, "M2S0")?;
        }
        self.liaison()?.envoyer(&trame)?;
        self.journal(msg!("service.bini", textes = panneau.textes(&positions)), Niveau::Ok);
        self.retenir(trame, adresse, GenreEnvoi::Bini, suivi, positions);
        self.prevoir_relecture(adresse);
        self.planifier_maintien();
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
        let attendus = self.modules_attendus();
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
                    if let Some(m) = r.probleme(a).filter(|_| a < attendus || r != Reponse::Rien) {
                        self.noter(m, Niveau::Alerte);
                    }
                }
            }
        }
        Ok(())
    }

    /// Nombre de modules du tableau (Sierre : 8, adresses 0 à 7).
    fn modules_attendus(&self) -> u8 {
        u8::try_from(self.partage.panneau().modules.len()).unwrap_or(ATTENDUES)
    }

    fn chercher_par_cotapi(&mut self) -> Result<Resultat, Echec> {
        self.journal(msg!("modcot.recherche"), Niveau::Info);
        let partage = Arc::clone(&self.partage);
        self.fiches = None;
        let mut fiches = Vec::new();
        self.lire_adresses(adresses_cherchees(), &mut fiches)?;
        // Aucun module : la liaison est en cause, inutile de tout parcourir.
        let attendus = self.modules_attendus();
        let manque = !fiches.is_empty() && fiches.len() < usize::from(attendus);
        if manque && !partage.arret.load(Ordering::Acquire) {
            self.noter(
                msg!("modcot.recherche_suite", nombre = fiches.len().to_string(), attendus = attendus.to_string()),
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

    /// Hors Sierre : la position doit exister dans le module, d'après le type
    /// qu'il donne à l'instant (lecture seule).
    fn verifier_course(&mut self, champs: &Champs) -> Result<Result<(), Msg>, Echec> {
        let (a, pos) = match essai_position(champs) {
            Ok((a, pos)) => (if champs.cavalier { 0 } else { a }, pos),
            Err(m) => return Ok(Err(m)),
        };
        let lu = match &mut self.connexion {
            Some(Connexion::Modules(b)) => b.type_module(a)?,
            Some(Connexion::ModulesCotapi(m)) => match m.lecture(LIRE_TYPE, a)? {
                Reponse::Octets(o) => o.first().copied(),
                _ => None,
            },
            // pas connecté aux modules : l'assistant le dit lui-même
            Some(Connexion::Tableau(_)) | None => return Ok(Ok(())),
        };
        Ok(match lu.and_then(crate::calibration::palettes) {
            None => Err(msg!("panneau.module_non_lu")),
            Some(n) if pos >= n => Err(msg!(
                "cotapi.position_hors_plage",
                position = pos.to_string(),
                max = (n - 1).to_string(),
                positions = n.to_string(),
            )),
            Some(_) => Ok(()),
        })
    }

    /// Refus hors Sierre (None : action permise).
    fn refus_hors_sierre(&mut self, action: Action, champs: &Champs) -> Result<Option<Msg>, Echec> {
        if self.partage.panneau().est_sierre() {
            return Ok(None);
        }
        // le refus précédent ne reste pas affiché après une action permise
        self.assistant.message = None;
        if ecrit_dans_un_module(action) {
            return Ok(Some(msg!("panneau.ecriture_bloquee")));
        }
        if action == Action::Aller {
            return Ok(self.verifier_course(champs)?.err());
        }
        Ok(None)
    }

    fn palinc(&mut self, action: Action, champs: &Champs) -> Result<Resultat, Echec> {
        // avant la séparation des chemins : contrôleur, bus direct, simulateur
        if let Some(raison) = self.refus_hors_sierre(action, champs)? {
            let partage = Arc::clone(&self.partage);
            self.assistant.signaler(raison, &|m: Msg, n: Niveau| partage.journal(m, n));
            return Ok(Resultat::Palinc { assistant: self.assistant.clone(), maj: Box::default() });
        }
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
            self.relacher();
            self.journal(msg!("service.liaison_perdue"), Niveau::Erreur);
            self.partage.publier(|e| {
                e.connecte = false;
                e.cible = None;
                e.port = None;
                e.veille = None;
            });
        }
    }

    /// Attente avant la prochaine échéance ; `None` : attendre un message.
    fn delai_echeance(&self) -> Option<Duration> {
        let maintenant = self.cfg.horloge.maintenant();
        let reste = |t: Duration| t.saturating_sub(maintenant);
        let maintien = self.prochain_maintien.map(reste);
        let relecture = self.relecture.map(|(t, _)| reste(t));
        let compte = self.compte.map(|c| reste(c.fin));
        let echue = [compte, relecture].into_iter().flatten().any(|d| d.is_zero());
        if echue && self.partage.occupe.load(Ordering::Acquire) {
            return Some(CEDER);
        }
        [maintien, relecture, compte.map(|c| c.min(RELECTURE_HEURE))].into_iter().flatten().min()
    }

    /// L'échéance de la durée d'abord : un affichage périmé n'est jamais renvoyé.
    fn verifier_echeances(&mut self) {
        match self.compte {
            Some(c) if self.cfg.horloge.maintenant() >= c.fin => self.mettre_en_veille(c.adresse),
            _ => {
                self.corriger_heure();
                self.relire_envoi();
                self.verifier_maintien();
            }
        }
    }

    /// L'horloge du PC a été corrigée : l'heure annoncée la suit, pas la durée.
    fn corriger_heure(&mut self) {
        let Some(c) = &mut self.compte else { return };
        let reste = c.fin.saturating_sub(self.cfg.horloge.maintenant());
        let fin_ms = self.cfg.horloge.epoque_ms() + reste.as_millis() as i64;
        if (fin_ms - c.fin_ms).abs() > ECART_HEURE_MS {
            c.fin_ms = fin_ms;
            self.publier_veille();
        }
    }

    // --------------------------------------------- durée de l'affichage, veille
    /// La durée part de maintenant, ou s'annule : sans limite, « Maintenir »
    /// décoché, suivi en route, BLEU ou BINI sur le tableau.
    fn relancer_compte(&mut self) {
        let p = self.partage.parametres();
        let limitee = p.maintenir && p.duree_min > 0 && !self.suivi_en_route;
        let affichage = self.montre.filter(|(genre, _)| limitee && *genre == GenreEnvoi::Affichage);
        self.compte = affichage.map(|(_, adresse)| {
            let duree = Duration::from_secs(60 * u64::from(p.duree_min));
            let h = &self.cfg.horloge;
            Compte { fin: h.maintenant() + duree, fin_ms: h.epoque_ms() + duree.as_millis() as i64, adresse }
        });
    }

    /// Ce que montrera la veille, et pourquoi pas BINI s'il est demandé.
    fn veille(&self) -> (Veille, Option<Msg>) {
        if self.partage.parametres().veille == Veille::Bleu {
            return (Veille::Bleu, None);
        }
        let panneau = self.partage.panneau();
        let ordre = || (!self.partage.ordre_accepte(&panneau)).then(|| msg!("panneau.ordre_a_confirmer"));
        match panneau.raison_bini().or_else(ordre) {
            None => (Veille::Bini, None),
            raison => (Veille::Bleu, raison),
        }
    }

    fn etat_veille(&self) -> Option<EtatVeille> {
        if let Some(c) = self.compte {
            let (ensuite, raison) = self.veille();
            return Some(EtatVeille::Compte { fin: c.fin_ms, ensuite, raison });
        }
        self.en_veille.clone().map(|(montre, raison)| EtatVeille::EnVeille { montre, raison })
    }

    fn publier_veille(&self) {
        let veille = self.etat_veille();
        if verrou(&self.partage.etat).veille != veille {
            self.partage.publier(|e| e.veille = veille);
        }
    }

    /// Durée écoulée : BLEU ou BINI, par les fonctions des boutons. Une
    /// opération qui attend son tour passe avant.
    fn mettre_en_veille(&mut self, adresse: u8) {
        let partage = Arc::clone(&self.partage);
        let _entretien = verrou(&partage.entretien);
        if self.partage.occupe.swap(true, Ordering::AcqRel) {
            return;
        }
        self.partage.publier(|e| e.occupe = true);
        // périmé, quoi qu'il arrive à l'envoi
        (self.compte, self.derniere_trame, self.montre) = (None, None, None);
        self.journal(msg!("service.veille", duree = self.partage.parametres().duree_min), Niveau::Info);
        let (mut montre, mut raison) = self.veille();
        let mut envoi = if montre == Veille::Bini { self.bini(adresse, false) } else { Ok(Resultat::Rien) };
        if let Err(Echec::Message(m)) = &envoi {
            (montre, raison) = (Veille::Bleu, Some(m.clone())); // palette changée à l'instant
        }
        if montre == Veille::Bleu {
            if let Some(r) = &raison {
                self.journal(msg!("service.veille_sans_bini", raison = r.clone()), Niveau::Alerte);
            }
            envoi = self.effacer(adresse, false);
        }
        match envoi {
            Ok(_) => self.en_veille = Some((montre, raison)),
            Err(Echec::Io(e)) => {
                let operation = if montre == Veille::Bini { Operation::Bini } else { Operation::Effacer }.nom();
                self.journal(msg!("service.erreur_operation", operation = operation, erreur = depuis_io(&e)), Niveau::Erreur);
                self.perte_liaison();
            }
            Err(Echec::Message(_)) => {} // déjà au journal
        }
        self.planifier_maintien();
        let veille = self.etat_veille();
        self.partage.occupe.store(false, Ordering::Release);
        self.partage.publier(|e| {
            e.occupe = false;
            e.veille = veille;
        });
    }

    // ----------------------------------------------------------- maintien
    /// Affichage tenu, ou réglage « Maintenir l'affichage ». Avec une durée
    /// choisie, seulement ce qui a été envoyé sur cette liaison : entretenir un
    /// affichage d'avant, sans compte, le laisserait sans limite.
    fn a_maintenir(&self, p: Parametres) -> bool {
        self.tenue != Tenue::Aucune || p.maintenir && (p.duree_min == 0 || self.montre.is_some())
    }

    /// Le tableau `adresse` vient de répondre ou de recevoir quelque chose.
    fn noter_dialogue(&mut self, adresse: u8) {
        if let Some((quand, _)) = self.dialogue.as_mut().filter(|(_, a)| *a == adresse) {
            *quand = self.cfg.horloge.maintenant();
        }
    }

    fn affichage_disparu(&self) -> bool {
        self.dialogue.is_some_and(|(quand, _)| self.cfg.horloge.maintenant() >= quand + MISE_AU_BLEU)
    }

    /// « Maintenir » recoché trop tard : l'application ne ramène pas toute seule
    /// un affichage qui n'est peut-être plus là.
    fn oublier_affichage_disparu(&mut self) {
        if self.tenue != Tenue::Aucune || !self.affichage_disparu() {
            return;
        }
        if matches!(self.montre, Some((GenreEnvoi::Affichage, _))) {
            self.journal(msg!("service.affichage_oublie"), Niveau::Alerte);
        }
        (self.derniere_trame, self.dialogue, self.montre) = (None, None, None);
    }

    /// « Maintenir » recoché à temps : le premier maintien vient avant la mise au
    /// bleu, comptée depuis le dernier dialogue.
    fn avancer_maintien(&mut self) {
        if let (Some(prochain), Some((quand, _))) = (&mut self.prochain_maintien, self.dialogue) {
            *prochain = (*prochain).min(quand + MISE_AU_BLEU - MARGE_BLEU);
        }
    }

    /// Durée changée, ou BLEU envoyé : le maintien s'arrête, ou commence. En
    /// route, son échéance ne bouge pas : la repousser à chaque chiffre tapé
    /// laisserait le contrôleur sans dialogue. En envoi seul, rien à commencer
    /// ici : un affichage s'en charge, et BLEU n'en a pas besoin.
    fn ajuster_maintien(&mut self) {
        let p = self.partage.parametres();
        if !self.a_maintenir(p) {
            self.prochain_maintien = None;
            if p.maintenir {
                self.derniere_trame = None; // d'avant cette liaison : elle ne revient pas, même « Sans limite »
            }
        } else if self.prochain_maintien.is_none() && !p.envoi_seul {
            self.planifier_maintien();
        }
    }

    fn planifier_maintien(&mut self) {
        let p = self.partage.parametres();
        self.prochain_maintien = (self.a_maintenir(p) && matches!(self.connexion, Some(Connexion::Tableau(_)))).then(|| {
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
        if !self.a_maintenir(p) || !matches!(self.connexion, Some(Connexion::Tableau(_))) {
            return;
        }
        self.entretenir(|fil| fil.maintenir(p), |erreur| msg!("service.maintien_erreur", erreur = erreur));
        self.planifier_maintien();
    }

    /// Travail du fil lui-même, entre deux opérations. Faux : une opération
    /// attend son tour, elle passe d'abord.
    fn entretenir(&mut self, travail: impl FnOnce(&mut Fil) -> Result<(), Echec>, panne: impl FnOnce(Msg) -> Msg) -> bool {
        let partage = Arc::clone(&self.partage);
        let _entretien = verrou(&partage.entretien);
        if self.partage.occupe.swap(true, Ordering::AcqRel) {
            return false;
        }
        self.partage.publier(|e| e.occupe = true);
        if let Err(Echec::Io(e)) = travail(self) {
            self.journal(panne(depuis_io(&e)), Niveau::Erreur);
            self.perte_liaison();
        }
        self.partage.occupe.store(false, Ordering::Release);
        self.partage.publier(|e| e.occupe = false);
        true
    }

    /// Échéance de « Vérifier après » : le dernier envoi est relu, une fois.
    fn relire_envoi(&mut self) {
        let Some((_, adresse)) = self.relecture.filter(|(t, _)| self.cfg.horloge.maintenant() >= *t) else { return };
        if self.partage.parametres().envoi_seul || !matches!(self.connexion, Some(Connexion::Tableau(_))) {
            self.relecture = None; // réglage changé entre-temps
            return;
        }
        let nom = Operation::LireEtat.nom();
        if self.entretenir(|fil| fil.controler(adresse), |erreur| msg!("service.erreur_operation", operation = nom, erreur = erreur)) {
            self.relecture = None;
        }
    }

    fn maintenir(&mut self, p: Parametres) -> Result<(), Echec> {
        let trame = self.derniere_trame.clone();
        // le tableau qui montre l'affichage, même si l'adresse a changé depuis
        let adresse = self.montre.map_or(p.adresse, |(_, adresse)| adresse);
        if p.envoi_seul {
            if let Some(trame) = trame {
                self.liaison()?.envoyer(&trame)?;
                self.noter_dialogue(adresse);
                self.journal(msg!("service.maintien_renvoi"), Niveau::Info);
            }
            return Ok(());
        }
        let r = self.liaison()?.questionner(adresse, "S0", ESSAIS_QUESTION)?;
        if r.brut.is_empty() {
            self.journal(msg!("service.maintien_silence"), Niveau::Alerte);
            return Ok(());
        }
        self.noter_dialogue(adresse);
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

/// La configuration relue (R4) contredit le tableau choisi : mauvaise gare ou
/// mauvais type. À Sierre, `formater_reponses` le dit déjà.
fn alerte_configuration(panneau: &Panneau, questions: &[String], reponses: &[String]) -> Option<Msg> {
    if panneau.est_sierre() {
        return None;
    }
    let rep = questions.iter().zip(reponses).find(|(q, r)| q.as_str() == "R4" && !r.is_empty())?.1;
    let lue = panneau.lignes_relues(rep, "R4").into_iter().next()?;
    let attendue = panneau.r4_attendu();
    if lue.chars().count() != panneau.modules.len() {
        return Some(msg!("panneau.r4_longueur", lus = lue.chars().count(), attendus = panneau.modules.len()));
    }
    (lue != attendue).then(|| msg!("panneau.r4_different", lue = lue, attendue = attendue))
}
