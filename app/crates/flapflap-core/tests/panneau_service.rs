//! Le fil série avec un tableau choisi : BINI et sa tenue, envois du suivi,
//! changement de tableau, tableaux inventés de 6 et 7 modules de bout en bout,
//! et aucun octet d'écriture dans un module hors Sierre.

mod fictif;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use fictif::{hautepierre, lire, valbourg};
use flapflap_core::bus_modules::BusModules;
use flapflap_core::diagnostic::{masquer_textes, textes_prives};
use flapflap_core::cotapi::{hexa, lisible, ADRESSE_DEFAUT};
use flapflap_core::horloge::{DateHeure, Horloge, HorlogeVirtuelle};
use flapflap_core::liaison::Liaison;
use flapflap_core::message::Message;
use flapflap_core::modules_cotapi::{decoder, Ecriture, ModulesCotapi, LIRE_POSITION, PALETTE_VISIBLE};
use flapflap_core::msg;
use flapflap_core::palinc::{Action, Assistant, Champs, Maj};
use flapflap_core::panneau::{lister, Panneau};
use flapflap_core::port::{Format, InfoPort, Port};
use flapflap_core::service::*;
use flapflap_core::simulateur::bus::Bus;
use flapflap_core::simulateur::cotapi::Cotapi;
use flapflap_core::simulateur::{Appareil, Temoin};
use flapflap_core::Niveau;

const BINI: &str = "01 12 30 32 30 02 0C 20 20 20 20 20 20 24 22 04";
const BLEU: &str = "01 12 30 32 30 02 0C 20 20 20 20 20 20 20 20 04";
const TROIS_MINUTES: Duration = Duration::from_secs(180);
const UNE_MINUTE: Duration = Duration::from_secs(60);

type Rappel = Box<dyn Fn(&str, &Arc<Service>) + Send + Sync>;

#[derive(Default)]
struct Enregistreur {
    journal: Mutex<Vec<(String, Niveau)>>,
    alertes: Mutex<Vec<String>>,
    relus: Mutex<Vec<Option<Vec<Option<i32>>>>>,
    envois: Mutex<Vec<Envoi>>,
    /// Appelé à chaque ligne du journal, depuis le fil série.
    rappel: Mutex<Option<Rappel>>,
    service: OnceLock<Arc<Service>>,
}

impl Sortie for Enregistreur {
    fn journal(&self, message: &Message, niveau: Niveau) {
        let texte = message.to_string();
        self.journal.lock().unwrap().push((texte.clone(), niveau));
        if let (Some(r), Some(s)) = (self.rappel.lock().unwrap().as_ref(), self.service.get()) {
            r(&texte, s);
        }
    }
    fn etat(&self, _: &EtatService) {}
    fn alertes(&self, alertes: &[Message]) {
        self.alertes.lock().unwrap().extend(alertes.iter().map(ToString::to_string));
    }
    fn relu(&self, positions: Option<&[Option<i32>]>) {
        self.relus.lock().unwrap().push(positions.map(<[_]>::to_vec));
    }
    fn progression(&self, _: Option<u8>) {}
    fn envoye(&self, envoi: &Envoi) {
        self.envois.lock().unwrap().push(envoi.clone());
    }
}

/// Matériel simulé dont chaque écriture sur le port est gardée. `reel` : se
/// présente comme du vrai matériel (verrous de la 0.7.0 actifs).
struct Espion {
    simule: Arc<FabriqueSimulee>,
    ecrits: Arc<Mutex<Vec<Vec<u8>>>>,
    reel: bool,
}

struct PortEspion {
    port: Box<dyn Port>,
    ecrits: Arc<Mutex<Vec<Vec<u8>>>>,
}

impl Fabrique for Espion {
    fn lister(&self) -> Result<Vec<InfoPort>, String> {
        self.simule.lister()
    }
    fn ouvrir(&self, nom: &str, format: Format, cible: Cible) -> Result<Box<dyn Port>, String> {
        Ok(Box::new(PortEspion { port: self.simule.ouvrir(nom, format, cible)?, ecrits: self.ecrits.clone() }))
    }
    fn simulateur(&self) -> bool {
        !self.reel
    }
    fn changer_panneau(&self, p: &Panneau) {
        self.simule.changer_panneau(p);
    }
}

impl Port for PortEspion {
    fn nom(&self) -> String {
        self.port.nom()
    }
    fn format(&self) -> Format {
        self.port.format()
    }
    fn ecrire(&mut self, octets: &[u8]) -> std::io::Result<()> {
        self.ecrits.lock().unwrap().push(octets.to_vec());
        self.port.ecrire(octets)
    }
    fn lire(&mut self, delai: Duration) -> std::io::Result<Vec<u8>> {
        self.port.lire(delai)
    }
    fn vider_entree(&mut self) -> std::io::Result<()> {
        self.port.vider_entree()
    }
    fn attendre_emission(&mut self) -> std::io::Result<()> {
        self.port.attendre_emission()
    }
    fn rts(&mut self, niveau: bool) -> std::io::Result<()> {
        self.port.rts(niveau)
    }
    fn dtr(&mut self, niveau: bool) -> std::io::Result<()> {
        self.port.dtr(niveau)
    }
    fn break_ligne(&mut self, actif: bool) -> std::io::Result<()> {
        self.port.break_ligne(actif)
    }
}

struct Banc {
    service: Arc<Service>,
    sortie: Arc<Enregistreur>,
    horloge: Arc<HorlogeVirtuelle>,
    cotapi: Temoin<Cotapi>,
    bus: Temoin<Bus>,
    ecrits: Arc<Mutex<Vec<Vec<u8>>>>,
    dossier: PathBuf,
}

impl Drop for Banc {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dossier);
    }
}

fn banc_de(panneau: Option<Arc<Panneau>>, reel: bool) -> Banc {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let horloge = Arc::new(HorlogeVirtuelle::new());
    let simule = Arc::new(FabriqueSimulee::new(horloge.clone()));
    let (cotapi, bus) = (simule.cotapi.clone(), simule.bus.clone());
    let ecrits = Arc::new(Mutex::new(Vec::new()));
    let sortie = Arc::new(Enregistreur::default());
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dossier = std::env::temp_dir().join(format!("flapflap-panneau-service-{}-{n}", std::process::id()));
    let service = Arc::new(Service::demarrer(Config {
        fabrique: Arc::new(Espion { simule, ecrits: ecrits.clone(), reel }),
        horloge: horloge.clone(),
        sortie: sortie.clone(),
        heure: Arc::new(|| DateHeure { annee: 2026, mois: 12, jour: 27, heure: 9, minute: 5, seconde: 7 }),
        chemin_protocole: dossier.join("Palinc.log"),
    }));
    let _ = sortie.service.set(service.clone());
    if let Some(p) = panneau {
        service.choisir_panneau(p).unwrap();
    }
    Banc { service, sortie, horloge, cotapi, bus, ecrits, dossier }
}

fn banc() -> Banc {
    banc_de(None, false)
}

impl Banc {
    fn regler(&self, envoi_seul: bool, maintenir: bool) {
        self.service.parametres(Parametres { envoi_seul, maintenir, adresse: ADRESSE_DEFAUT, ..Parametres::default() });
        self.service.tic(); // le fil série a replanifié avant que l'horloge avance
    }
    fn ouvrir(&self, cible: Cible) -> Result<Resultat, Message> {
        let (bauds, format) = if cible == Cible::Modules { (19200, "8N2") } else { (9600, "7E1") };
        self.service.executer(Operation::Connecter(ParametresConnexion {
            port: PORT_SIMULE.into(),
            bauds,
            format: format.into(),
            cible,
            rts_emission: false,
        }))
    }
    fn connecter(&self, envoi_seul: bool, maintenir: bool) {
        self.regler(envoi_seul, maintenir);
        self.ouvrir(Cible::Tableau).unwrap();
    }
    fn faire(&self, op: Operation) {
        self.service.executer(op).unwrap_or_else(|e| panic!("{e}\n{}", self.journal()));
    }
    fn passer(&self, duree: Duration) {
        self.horloge.attendre(duree);
        self.service.tic();
    }
    /// Affichages reçus par le contrôleur, questions exclues.
    fn affichages(&self) -> Vec<String> {
        self.cotapi.appareil().recus.iter().filter(|t| t.get(5) == Some(&0x02)).map(|t| hexa(t)).collect()
    }
    fn questions(&self) -> u32 {
        self.cotapi.appareil().questions
    }
    fn journal(&self) -> String {
        self.sortie.journal.lock().unwrap().iter().map(|l| l.0.clone()).collect::<Vec<_>>().join("\n")
    }
    fn envois(&self) -> Vec<(GenreEnvoi, bool)> {
        self.sortie.envois.lock().unwrap().iter().map(|e| (e.genre, e.suivi)).collect()
    }
    fn palinc(&self, action: Action, champs: &Champs) -> (Assistant, Maj) {
        match self.service.executer(Operation::Palinc { action, champs: Box::new(champs.clone()) }) {
            Ok(Resultat::Palinc { assistant, maj }) => (assistant, *maj),
            r => panic!("{action:?} : {r:?}"),
        }
    }
}

fn afficher(positions: &[i32]) -> Operation {
    Operation::Afficher { positions: positions.to_vec(), verifier: false, delai: 13 }
}

/// 14:32, le reste au bleu (Sierre).
const DEPART: [i32; 8] = [14, 1, 39, 61, 61, 61, 61, 26];

// ------------------------------------------------------------------ BINI
#[test]
fn bini_et_bleu_a_l_octet_sur_le_materiel_simule() {
    for envoi_seul in [true, false] {
        let b = banc();
        b.connecter(envoi_seul, false);
        b.faire(Operation::Bini);
        b.faire(Operation::Effacer);
        assert_eq!(b.affichages(), [BINI, BLEU]);
        // les mêmes octets sont sortis du port
        let ports: Vec<String> = b.ecrits.lock().unwrap().iter().filter(|t| t.get(5) == Some(&0x02)).map(|t| hexa(t)).collect();
        assert_eq!(ports, [BINI, BLEU]);
        assert_eq!(b.envois(), [(GenreEnvoi::Bini, false), (GenreEnvoi::Bleu, false)]);
        let positions: Vec<Vec<i32>> = b.sortie.envois.lock().unwrap().iter().map(|e| e.positions.clone()).collect();
        assert_eq!(positions, [vec![39, 61, 39, 61, 61, 61, 3, 1], vec![39, 61, 39, 61, 61, 61, 61, 61]]);
        assert!(b.journal().lines().any(|l| l == "BINI envoyé : Ne montez pas, svpl."), "{}", b.journal());
    }
}

/// Envoi seul, « Maintenir l'affichage » décoché : BINI repart quand même,
/// toutes les 3 minutes, sans limite.
#[test]
fn bini_tenu_en_envoi_seul_sans_maintien() {
    let b = banc();
    b.connecter(true, false);
    b.faire(Operation::Bini);
    b.passer(TROIS_MINUTES - Duration::from_secs(1));
    assert_eq!(b.affichages().len(), 1, "pas avant l'échéance");
    b.passer(Duration::from_secs(1));
    assert_eq!(b.affichages(), [BINI, BINI]);
    for _ in 0..40 {
        b.passer(TROIS_MINUTES); // deux heures
    }
    assert_eq!(b.affichages(), vec![BINI; 42]);
    assert_eq!(b.questions(), 0, "envoi seul : aucune question");
    // les renvois ne sont pas de nouveaux envois
    assert_eq!(b.envois(), [(GenreEnvoi::Bini, false)]);
}

/// Relecture, « Maintenir » décoché : S0 chaque minute, et renvoi après un
/// redémarrage du contrôleur.
#[test]
fn bini_tenu_en_relecture_sans_maintien() {
    let b = banc();
    b.connecter(false, false);
    b.faire(Operation::Bini);
    let avant = b.questions();
    b.passer(UNE_MINUTE);
    b.passer(UNE_MINUTE);
    assert_eq!(b.questions(), avant + 2, "S0 chaque minute");
    assert_eq!(b.affichages(), [BINI], "rien à renvoyer");
    b.cotapi.appareil().break_recu(Duration::from_millis(250)); // coupure de courant
    b.passer(UNE_MINUTE);
    assert_eq!(b.affichages(), [BINI, BINI]);
}

/// Décocher « Maintenir » pendant un BINI ne l'arrête pas ; l'envoi suivant
/// reprend le réglage.
#[test]
fn decocher_maintenir_pendant_un_bini() {
    for envoi_seul in [true, false] {
        let echeance = if envoi_seul { TROIS_MINUTES } else { UNE_MINUTE };
        let b = banc();
        b.connecter(envoi_seul, true);
        b.faire(Operation::Bini);
        b.regler(envoi_seul, false);
        let activite = |b: &Banc| if envoi_seul { b.affichages().len() as u32 } else { b.questions() };
        let avant = activite(&b);
        b.passer(echeance);
        assert_eq!(activite(&b), avant + 1, "tenu (envoi seul : {envoi_seul})");
        // un envoi manuel : le réglage décoché s'applique de nouveau
        b.faire(afficher(&DEPART));
        let avant = activite(&b);
        for _ in 0..5 {
            b.passer(echeance);
        }
        assert_eq!(activite(&b), avant, "plus de maintien (envoi seul : {envoi_seul})");
        // recoché avant la mise au bleu du contrôleur : le maintien reprend
        b.faire(afficher(&DEPART));
        let avant = activite(&b);
        b.passer(minutes(4));
        b.regler(envoi_seul, true);
        b.passer(echeance);
        assert_eq!(activite(&b), avant + 1);
    }
}

#[test]
fn bleu_arrete_un_bini_tenu() {
    let b = banc();
    b.connecter(true, false);
    b.faire(Operation::Bini);
    b.faire(Operation::Effacer);
    b.passer(TROIS_MINUTES);
    b.passer(TROIS_MINUTES);
    assert_eq!(b.affichages(), [BINI, BLEU]);
}

/// Une déconnexion ou une liaison perdue le termine : rien ne repart tout seul
/// après une reconnexion.
#[test]
fn la_deconnexion_termine_un_bini() {
    for perte in [false, true] {
        let b = banc();
        b.connecter(true, true);
        b.faire(Operation::Bini);
        if perte {
            b.cotapi.debrancher();
            b.passer(TROIS_MINUTES);
            assert!(!b.service.etat().connecte, "{}", b.journal());
            continue; // le port simulé reste débranché
        }
        b.faire(Operation::Deconnecter);
        b.connecter(false, true);
        b.cotapi.appareil().break_recu(Duration::from_millis(250));
        b.passer(UNE_MINUTE);
        assert_eq!(b.affichages(), [BINI], "{}", b.journal());
    }
}

/// Un affichage ordinaire garde le comportement de la 0.7.0 après reconnexion.
#[test]
fn un_affichage_ordinaire_repart_apres_reconnexion() {
    let b = banc();
    b.connecter(false, true);
    b.faire(afficher(&DEPART));
    b.faire(Operation::Deconnecter);
    b.ouvrir(Cible::Tableau).unwrap();
    b.cotapi.appareil().break_recu(Duration::from_millis(250));
    b.passer(UNE_MINUTE);
    assert_eq!(b.affichages().len(), 2);
}

// ------------------------------------------------------------------ suivi
/// « Comme en gare » : ses envois sont tenus tant que le suivi est actif, son
/// BINI au-delà ; l'événement `envoye` dit d'où vient chaque envoi.
#[test]
fn envois_du_suivi_tenus_puis_liberes() {
    let b = banc();
    b.connecter(true, false);
    let jeton = b.service.jeton();
    b.service.executer_suivi(afficher(&DEPART), jeton).unwrap();
    b.passer(TROIS_MINUTES);
    assert_eq!(b.affichages().len(), 2, "tenu pendant le suivi");
    b.service.liberer_suivi();
    b.passer(TROIS_MINUTES);
    assert_eq!(b.affichages().len(), 2, "suivi arrêté : le réglage décoché s'applique");

    b.service.executer_suivi(Operation::Bini, jeton).unwrap();
    b.service.liberer_suivi();
    b.passer(TROIS_MINUTES);
    assert_eq!(b.affichages()[2..], [BINI, BINI], "le BINI du suivi reste");
    b.service.executer_suivi(Operation::Effacer, jeton).unwrap();
    b.passer(TROIS_MINUTES);
    assert_eq!(b.affichages()[4..], [BLEU, BLEU]);
    b.faire(Operation::Bini);
    assert_eq!(b.envois(), [
        (GenreEnvoi::Affichage, true),
        (GenreEnvoi::Bini, true),
        (GenreEnvoi::Bleu, true),
        (GenreEnvoi::Bini, false),
    ]);
}

#[test]
fn une_commande_manuelle_arrete_le_suivi() {
    let manuelles: Vec<fn() -> Operation> =
        vec![|| afficher(&DEPART), || Operation::Effacer, || Operation::Bini, || Operation::Reinitialiser, || Operation::Deconnecter];
    for manuelle in manuelles {
        let b = banc();
        b.connecter(true, false);
        let jeton = b.service.jeton();
        b.service.executer_suivi(afficher(&DEPART), jeton).unwrap();
        b.faire(manuelle());
        let n = b.affichages().len();
        let e = b.service.executer_suivi(Operation::Effacer, jeton).unwrap_err();
        assert_eq!(e.cle, "gare.arrete_manuel");
        assert_eq!(b.affichages().len(), n, "rien ne recouvre la commande manuelle");
    }
    // lire l'état ne change pas l'affichage : le suivi continue
    let b = banc();
    b.connecter(false, false);
    let jeton = b.service.jeton();
    b.faire(Operation::LireEtat);
    b.service.executer_suivi(Operation::Bini, jeton).unwrap();
    // seuls les envois passent par le suivi
    assert_eq!(b.service.executer_suivi(Operation::Deconnecter, jeton).unwrap_err().cle, "commande.resultat_inattendu");
    assert!(b.service.etat().connecte);
}

/// Pendant une opération, le suivi est refusé sans ligne au journal ; à
/// l'inverse, une commande manuelle attend la fin d'un envoi du suivi.
#[test]
fn suivi_et_commande_manuelle_en_meme_temps() {
    let b = banc();
    b.connecter(true, false);
    let jeton = b.service.jeton();
    let refus = Arc::new(Mutex::new(None));
    let garde = refus.clone();
    *b.sortie.rappel.lock().unwrap() = Some(Box::new(move |texte, s| {
        if texte.starts_with("Lecture de l'état") {
            *garde.lock().unwrap() = s.executer_suivi(Operation::Bini, s.jeton()).err();
        }
    }));
    b.faire(Operation::LireEtat);
    assert_eq!(refus.lock().unwrap().take().unwrap().cle, "service.occupe", "{}", b.journal());
    assert!(!b.journal().contains("Une opération est déjà en cours"), "{}", b.journal());

    // clic sur BLEU pendant que le suivi envoie
    let clic = Arc::new(Mutex::new(None));
    let garde = clic.clone();
    *b.sortie.rappel.lock().unwrap() = Some(Box::new(move |texte, s| {
        if texte.starts_with("Envoyé : ") {
            let (service, avant) = (s.clone(), s.jeton());
            *garde.lock().unwrap() = Some(std::thread::spawn(move || service.executer(Operation::Effacer)));
            while s.jeton() == avant {
                std::thread::yield_now(); // le clic a bien eu lieu pendant l'envoi
            }
        }
    }));
    b.service.executer_suivi(afficher(&DEPART), jeton).unwrap();
    let clic = clic.lock().unwrap().take().expect("clic");
    clic.join().unwrap().unwrap_or_else(|e| panic!("refusé : {e}\n{}", b.journal()));
    assert_eq!(b.affichages().last().unwrap(), BLEU);
    assert_eq!(b.service.executer_suivi(Operation::Bini, jeton).unwrap_err().cle, "gare.arrete_manuel");
}

// ------------------------------------------------------------------ choix du tableau
#[test]
fn changer_de_tableau_efface_l_ancien() {
    let b = banc();
    b.connecter(true, true);
    b.faire(afficher(&DEPART));
    let jeton = b.service.jeton();
    let e = b.service.choisir_panneau(lire(&valbourg())).unwrap_err();
    assert_eq!(e.cle, "panneau.deconnecter_dabord");
    assert!(b.service.panneau().est_sierre());

    b.faire(Operation::Deconnecter);
    b.service.choisir_panneau(lire(&valbourg())).unwrap();
    assert_eq!(b.service.panneau().id, "valbourg-1");
    assert_ne!(b.service.jeton(), jeton);
    assert!(b.journal().contains("Tableau choisi : Valbourg."), "{}", b.journal());
    b.connecter(false, true);
    b.cotapi.appareil().break_recu(Duration::from_millis(250));
    b.passer(UNE_MINUTE);
    b.passer(UNE_MINUTE);
    assert_eq!(b.affichages(), Vec::<String>::new(), "la trame de Sierre ne part pas vers Valbourg");
    // une composition de Sierre (8 modules) ne passe pas sur 7
    let e = b.service.executer(afficher(&DEPART)).unwrap_err();
    assert_eq!(e.to_string(), "Affichage impossible : 7 positions attendues, 8 reçues");
}

/// Palette marquée à la main pendant la liaison : rien n'est envoyé, le suivi et
/// un BINI affiché continuent, un nouveau BINI est refusé.
#[test]
fn palette_obsolete_a_la_main_pendant_la_liaison() {
    let b = banc();
    b.connecter(true, false);
    b.faire(Operation::Bini);
    let (jeton, ecrits) = (b.service.jeton(), b.ecrits.lock().unwrap().len());
    b.service.definir_obsolete("via2", 3, Some(true)).unwrap();
    assert_eq!((b.service.jeton(), b.ecrits.lock().unwrap().len()), (jeton, ecrits));
    assert!(b.service.panneau().est_sierre(), "les modules de Sierre restent programmables");
    b.passer(TROIS_MINUTES);
    assert_eq!(b.affichages(), [BINI, BINI], "déjà affiché : tenu");

    let refus = b.service.executer(Operation::Bini).unwrap_err();
    assert_eq!(refus.cle, "affichage.bini_obsolete");
    assert_eq!(b.service.executer_suivi(Operation::Bini, b.service.jeton()).unwrap_err(), refus);
    // les mêmes palettes, à la main : elles s'envoient
    b.faire(afficher(&[39, 61, 39, 61, 61, 61, 3, 1]));
    b.service.retablir_obsoletes().unwrap();
    b.faire(Operation::Bini);
    assert_eq!(b.affichages(), [BINI; 4]);
    assert_eq!(b.service.definir_obsolete("via2", 61, Some(true)).unwrap_err().cle, "panneau.obsolete_inconnue");
}

/// Un choix reste attaché à son tableau : changement de tableau, réimport du
/// même identifiant, aperçu.
#[test]
fn palettes_obsoletes_gardees_par_tableau() {
    let b = banc_de(Some(lire(&valbourg())), false);
    b.service.definir_obsolete("via1", 12, Some(true)).unwrap();
    b.service.choisir_panneau(Panneau::sierre().clone()).unwrap();
    assert!(b.service.panneau().obsoletes_perso().is_empty());
    assert!(Arc::ptr_eq(&b.service.panneau(), Panneau::sierre()));
    b.service.definir_obsolete("via2", 3, Some(true)).unwrap();

    // réimporté : autre texte, autre module pour l'ancien choix
    let mut v = valbourg();
    v["modules"][3]["palettes"]["12"]["texte"] = "Montclair-Gare".into();
    assert!(b.service.avec_obsoletes(lire(&v)).module("via1").unwrap().est_obsolete(12), "aperçu");
    b.service.choisir_panneau(lire(&v)).unwrap();
    assert!(b.service.panneau().module("via1").unwrap().est_obsolete(12));
    assert!(!b.journal().contains("ignoré"), "{}", b.journal());
    v["modules"][3]["cle"] = "via_a".into();
    b.service.choisir_panneau(lire(&v)).unwrap();
    assert_eq!(b.service.panneau().obsoletes_perso().len(), 0);
    assert!(b.journal().contains("Valbourg : pas de palette n° 12 à marquer dans le module « via1 »"), "{}", b.journal());

    b.service.choisir_panneau(Panneau::sierre().clone()).unwrap();
    assert!(b.service.panneau().module("via2").unwrap().est_obsolete(3), "le choix de Sierre a suivi");
    // tableau introuvable : ce qui est affiché n'est pas le sien
    b.service.bloquer(msg!("panneau.introuvable", id = "valbourg-1"));
    assert_eq!(b.service.definir_obsolete("via2", 4, Some(true)).unwrap_err().cle, "panneau.introuvable");
    assert_eq!(b.service.retablir_obsoletes().unwrap_err().cle, "panneau.introuvable");
}

#[test]
fn tableau_introuvable_tout_est_refuse() {
    let b = banc();
    b.service.bloquer(msg!("panneau.introuvable", id = "valbourg-1"));
    b.regler(true, true);
    for cible in [Cible::Tableau, Cible::Modules, Cible::ModulesCotapi] {
        assert_eq!(b.ouvrir(cible).unwrap_err().cle, "panneau.introuvable");
    }
    for op in [afficher(&DEPART), Operation::Bini, Operation::Effacer] {
        assert_eq!(b.service.executer(op).unwrap_err().cle, "panneau.introuvable");
    }
    assert!(b.ecrits.lock().unwrap().is_empty());
    b.service.choisir_panneau(Panneau::sierre().clone()).unwrap();
    assert_eq!(b.service.blocage(), None);
    b.connecter(true, true);
}

#[test]
fn ordre_suppose_a_confirmer_avant_le_premier_envoi() {
    let p = lire(&hautepierre());
    let b = banc_de(Some(p.clone()), false);
    b.connecter(true, false);
    assert!(!b.service.ordre_accepte());
    let e = b.service.executer(afficher(&p.neutres())).unwrap_err();
    assert_eq!(e.cle, "panneau.ordre_a_confirmer");
    assert_eq!(b.service.executer(Operation::Bini).unwrap_err().cle, "service.bini_absent");
    assert!(b.affichages().is_empty());
    b.faire(Operation::Effacer); // des espaces partout : l'ordre n'y change rien
    assert_eq!(b.affichages(), ["01 12 30 32 30 02 0C 20 20 20 20 20 20 04"]);
    b.service.confirmer_ordre();
    b.faire(afficher(&p.neutres()));

    // BINI attend aussi la confirmation
    let mut v = valbourg();
    v["ordre_prouve"] = false.into();
    let b = banc_de(Some(lire(&v)), false);
    b.connecter(true, false);
    assert_eq!(b.service.executer(Operation::Bini).unwrap_err().cle, "panneau.ordre_a_confirmer");
    b.service.ordres_confirmes(["valbourg-1".to_owned()]);
    assert_eq!(b.service.executer(Operation::Bini).unwrap_err().cle, "panneau.ordre_a_confirmer", "l'identifiant seul ne suffit pas");
    b.service.ordres_confirmes([lire(&v).cle_ordre()]);
    b.faire(Operation::Bini);
}

/// Sans textes, le nombre de palettes est supposé : l'accord est demandé même
/// quand l'ordre du type est prouvé.
#[test]
fn tableau_sans_textes_a_confirmer_meme_si_l_ordre_est_prouve() {
    for genre in ["P5v(3)", "PF5v(3)", "P3v(2)"] {
        let gare = lister(&[]).into_iter().find(|p| p.type_panneau == genre && !p.textes).unwrap().gare;
        let p = Arc::new(Panneau::generique(genre, &gare, None).unwrap());
        assert!(p.ordre_prouve && !p.ordre_sur());
        assert!(!p.vue(false, None).ordre_confirme && p.vue(true, None).ordre_confirme);
        let b = banc_de(Some(p.clone()), true);
        b.connecter(true, false);
        assert!(!b.service.ordre_accepte());
        assert_eq!(b.service.executer(afficher(&p.neutres())).unwrap_err().cle, "panneau.ordre_a_confirmer", "{genre}");
        assert!(b.affichages().is_empty());
        b.service.confirmer_ordre();
        b.faire(afficher(&p.neutres()));
        assert_eq!(b.affichages().len(), 1);
    }
    // avec ses textes et un ordre prouvé : aucune question
    let b = banc_de(Some(lire(&valbourg())), true);
    assert!(b.service.ordre_accepte());
}

/// Réimport du même identifiant avec deux modules échangés : l'accord donné à
/// l'ancienne disposition ne vaut plus ; revenue, il vaut encore.
#[test]
fn accord_redemande_si_la_disposition_change() {
    let avant = hautepierre();
    let mut apres = hautepierre();
    let modules = apres["modules"].as_array_mut().unwrap();
    let n = modules.len();
    modules.swap(n - 1, n - 2);
    for (i, m) in modules.iter_mut().enumerate() {
        m["rang"] = i.into();
    }
    apres.as_object_mut().unwrap().remove("r4_attendu");
    let b = banc_de(Some(lire(&avant)), true);
    b.service.confirmer_ordre();
    assert!(b.service.ordre_accepte());
    b.service.choisir_panneau(lire(&apres)).unwrap();
    assert!(!b.service.ordre_accepte());
    b.connecter(true, false);
    let e = b.service.executer(afficher(&lire(&apres).neutres())).unwrap_err();
    assert_eq!(e.cle, "panneau.ordre_a_confirmer");
    assert!(b.affichages().is_empty());
    b.faire(Operation::Deconnecter);
    b.service.choisir_panneau(lire(&avant)).unwrap();
    assert!(b.service.ordre_accepte());
}

/// « Comme en gare » démarré pendant un changement de tableau aurait suivi la
/// gare de l'ancien : un jeton pris avant le remplacement n'est plus valable.
#[test]
fn jeton_pris_pendant_un_changement_de_tableau() {
    let b = banc();
    let pris = Arc::new(Mutex::new(None));
    let garde = pris.clone();
    *b.sortie.rappel.lock().unwrap() = Some(Box::new(move |_, s| {
        garde.lock().unwrap().get_or_insert((s.jeton(), s.panneau().id.clone()));
    }));
    b.service.choisir_panneau(lire(&valbourg())).unwrap();
    let (jeton, id) = pris.lock().unwrap().take().expect("ligne du journal pendant le changement");
    assert_eq!(id, "sierre-voie-3", "le tableau n'est pas encore remplacé");
    assert_ne!(b.service.jeton(), jeton);
    let e = b.service.executer_suivi(afficher(&lire(&valbourg()).neutres()), jeton).unwrap_err();
    assert_eq!(e.cle, "gare.arrete_manuel");
}

/// Le diagnostic masque les textes de tous les tableaux choisis depuis le
/// démarrage, même quand leur fichier n'existe plus.
#[test]
fn textes_des_tableaux_deja_quittes() {
    let b = banc();
    assert!(b.service.tableaux_utilises().is_empty());
    let sans_textes = Arc::new(Panneau::generique("P5v(3)", "Aarau", Some("4")).unwrap());
    for _ in 0..3 {
        for p in [lire(&valbourg()), lire(&hautepierre()), sans_textes.clone(), Panneau::sierre().clone()] {
            b.service.choisir_panneau(p).unwrap();
        }
    }
    let ids: Vec<String> = b.service.tableaux_utilises().iter().map(|p| p.id.clone()).collect();
    assert_eq!(ids, [lire(&valbourg()).id.clone(), lire(&hautepierre()).id.clone()], "une fois chacun");
    let mut corrige = valbourg();
    corrige["modules"][3]["palettes"]["12"]["texte"] = "Nouvelle-Combe".into();
    b.service.choisir_panneau(lire(&corrige)).unwrap();
    b.service.choisir_panneau(Panneau::sierre().clone()).unwrap();
    let prives = textes_prives(&b.service.tableaux_utilises());
    let ancien = lire(&valbourg()).modules[3].texte(12).unwrap().to_owned();
    for t in [ancien.as_str(), "Nouvelle-Combe"] {
        let ligne = masquer_textes(&[format!("Affichage : {t}, voie 1")], &prives);
        assert!(!ligne[0].contains(t), "{}", ligne[0]);
    }
}

// ------------------------------------------------------------------ 6 et 7 modules
#[test]
fn tableaux_de_6_et_7_modules_de_bout_en_bout() {
    for v in [hautepierre(), valbourg()] {
        let p = lire(&v);
        let n = p.modules.len();
        let b = banc_de(Some(p.clone()), false);
        b.service.confirmer_ordre();
        b.connecter(false, true);
        let alertes = b.sortie.alertes.lock().unwrap().clone();
        assert_eq!(alertes, Vec::<String>::new(), "R4 conforme : {}", b.journal());

        // une palette imprimée par module, à 7:05
        let mut positions: Vec<i32> = p.modules.iter().map(|m| *m.palettes.keys().next().unwrap() as i32).collect();
        positions[0] = p.position_heure(7).unwrap() as i32;
        positions[1] = p.position_minute(5).unwrap() as i32;
        b.faire(Operation::Afficher { positions: positions.clone(), verifier: true, delai: 13 });
        let trame = p.message(ADRESSE_DEFAUT, &positions).unwrap();
        assert_eq!(trame.len(), n + 8);
        assert_eq!(b.affichages(), [hexa(&trame)]);
        assert_eq!(b.cotapi.appareil().affiche(), [p.codes_face(&positions).unwrap()]);
        assert!(b.journal().contains(&format!("Envoyé : {}", lisible(&trame))));
        assert!(b.journal().contains("Toutes les palettes sont en place."), "{}", b.journal());
        let attendu: Vec<Option<i32>> = positions.iter().copied().map(Some).collect();
        assert_eq!(b.sortie.relus.lock().unwrap().last(), Some(&Some(attendu)));

        b.faire(Operation::LireEtat);
        let j = b.journal();
        assert!(j.contains("7.") && j.contains("Destination"), "{j}");
        assert!(!j.contains("Sierre") && !j.contains("pas de réponse complète") && !j.contains("longueur"), "{j}");
        if !p.bini.is_empty() {
            b.faire(Operation::Bini);
            assert!(b.journal().contains("BINI envoyé : Accès interdit, merci"), "{}", b.journal());
            assert_eq!(b.cotapi.appareil().affiche(), [p.codes_face(&p.positions_bini().unwrap()).unwrap()]);
        }
        b.faire(Operation::Effacer);
        assert_eq!(b.cotapi.appareil().affiche(), [" ".repeat(n)]);
        // maintien ordinaire
        b.cotapi.appareil().break_recu(Duration::from_millis(250));
        b.passer(UNE_MINUTE);
        assert_eq!(b.affichages().last(), Some(&hexa(&p.message(ADRESSE_DEFAUT, &p.neutres()).unwrap())));

        // les modules se lisent par les deux chemins
        b.faire(Operation::Deconnecter);
        for cible in [Cible::ModulesCotapi, Cible::Modules] {
            b.ouvrir(cible).unwrap();
            match b.service.executer(Operation::ChercherModules).unwrap() {
                Resultat::Modules { lignes, .. } => assert_eq!(lignes.len(), n, "{cible:?} : {}", b.journal()),
                r => panic!("{r:?}"),
            }
            b.faire(Operation::Deconnecter);
        }
        assert!(!b.journal().contains("la recherche continue"), "{}", b.journal());
    }
}

/// Un autre tableau est au bout du câble : R4 le montre.
#[test]
fn configuration_relue_differente() {
    let b = banc_de(Some(lire(&valbourg())), false);
    b.cotapi.appareil().definir_configuration("4646666");
    b.connecter(false, false);
    let alertes = b.sortie.alertes.lock().unwrap().join("\n");
    assert_eq!(alertes, "Configuration relue « 4646666 », tableau choisi « 4666666 » : mauvaise gare, ou mauvais type ?");
    assert!(!b.journal().contains("Sierre"), "{}", b.journal());

    let b = banc_de(Some(lire(&valbourg())), false);
    b.cotapi.appareil().definir_configuration("46466666");
    b.connecter(false, false);
    let alertes = b.sortie.alertes.lock().unwrap().join("\n");
    assert_eq!(alertes, "Le tableau annonce 8 modules, 7 attendus : mauvaise gare, ou mauvais type ?");
}

// ------------------------------------------------------------------ verrous
/// Toutes les actions. Une action ajoutée ne compile pas tant qu'elle n'est
/// pas rangée ici, et `rang` vérifie qu'aucune ne manque à la liste.
fn actions() -> Vec<Action> {
    fn rang(a: Action) -> usize {
        match a {
            Action::Demarrer => 0,
            Action::Precedent => 1,
            Action::Suivant => 2,
            Action::Redemarrer => 3,
            Action::Tourner => 4,
            Action::Pulse1 => 5,
            Action::Pulse2 => 6,
            Action::Pas => 7,
            Action::Zero => 8,
            Action::Aller => 9,
            Action::Lire => 10,
            Action::Protocoler => 11,
            Action::NePasProtocoler => 12,
            Action::Reparer => 13,
            Action::Sauvegarder => 14,
            Action::Restaurer => 15,
            Action::TableCalculee => 16,
            Action::Tester => 17,
            Action::LireBrut => 18,
        }
    }
    let toutes = vec![
        Action::Demarrer, Action::Precedent, Action::Suivant, Action::Redemarrer, Action::Tourner, Action::Pulse1,
        Action::Pulse2, Action::Pas, Action::Zero, Action::Aller, Action::Lire, Action::Protocoler,
        Action::NePasProtocoler, Action::Reparer, Action::Sauvegarder, Action::Restaurer, Action::TableCalculee,
        Action::Tester, Action::LireBrut,
    ];
    assert!(toutes.iter().enumerate().all(|(i, a)| rang(*a) == i));
    toutes
}

const REFUSEES: [Action; 8] = [
    Action::Suivant, Action::Reparer, Action::Restaurer, Action::TableCalculee, Action::Zero, Action::Pas, Action::Pulse1,
    Action::Pulse2,
];

/// Commandes de module sorties du port, par le contrôleur (recodées après STX)
/// ou par le bus direct (FF commande adresse…).
fn commandes(ecrits: &[Vec<u8>]) -> Vec<u8> {
    ecrits
        .iter()
        .filter_map(|t| {
            if t.starts_with(&[0x04, 0x01]) {
                let stx = t.iter().position(|&b| b == 0x02)?;
                return decoder(t[stx + 1..].strip_suffix(&[0x0A])?)?.get(1).copied();
            }
            (t.first() == Some(&0xFF)).then(|| t[1])
        })
        .collect()
}

/// Écritures dans la mémoire d'un module : 8B à 8F, CB à CF.
fn ecritures(commandes: &[u8]) -> Vec<u8> {
    commandes.iter().copied().filter(|c| matches!(c, 0x8B..=0x8F | 0xCB..=0xCF)).collect()
}

fn champs() -> Champs {
    Champs {
        adresse: "5".into(),
        nouvelle_adresse: "9".into(),
        nb_positions: "62".into(),
        grand: true,
        position_calib: "12".into(),
        position_essai: "10".into(),
        place: "destination".into(),
        palette_visible: "3".into(),
        commande: "9D".into(),
        element: "0".into(),
        ..Champs::default()
    }
}

#[test]
fn aucune_ecriture_dans_un_module_hors_sierre() {
    for reel in [false, true] {
        for cible in [Cible::ModulesCotapi, Cible::Modules] {
            for v in [valbourg(), hautepierre()] {
                let b = banc_de(Some(lire(&v)), reel);
                b.service.confirmer_ordre();
                b.regler(true, true);
                b.ouvrir(cible).unwrap();
                b.faire(Operation::ChercherModules);
                let avant = b.bus.appareil().modules.clone();
                for confirme in [false, true] {
                    for action in actions() {
                        // la fenêtre 01 d'abord, comme un utilisateur
                        b.palinc(Action::Demarrer, &champs());
                        b.ecrits.lock().unwrap().clear();
                        let (assistant, maj) = b.palinc(action, &Champs { confirme, ..champs() });
                        let sorties = commandes(&b.ecrits.lock().unwrap());
                        assert_eq!(ecritures(&sorties), Vec::<u8>::new(), "{action:?} {cible:?} réel : {reel}");
                        if REFUSEES.contains(&action) {
                            assert_eq!(assistant.message.unwrap().cle, "panneau.ecriture_bloquee", "{action:?} {cible:?}");
                            assert!(sorties.is_empty() && maj.confirmer.is_none(), "{action:?} : aucun octet");
                        } else {
                            assert!(assistant.message.is_none_or(|m| m.cle != "panneau.ecriture_bloquee"), "{action:?} permise");
                        }
                    }
                }
                let apres = b.bus.appareil().modules.clone();
                let memoire = |m: &std::collections::BTreeMap<u8, flapflap_core::simulateur::bus::ModuleSimule>| {
                    m.iter().map(|(a, m)| (*a, m.type_module, m.serie, m.calibration.clone(), m.table_ouverte)).collect::<Vec<_>>()
                };
                assert_eq!(memoire(&apres), memoire(&avant));
            }
        }
    }
}

/// Le même espion voit bien les écritures de Sierre : le test ci-dessus peut
/// donc échouer.
#[test]
fn l_espion_voit_les_ecritures_de_sierre() {
    for (cible, adresse, attendue) in [(Cible::ModulesCotapi, "7", 0x8E), (Cible::Modules, "1", 0xCE)] {
        let b = banc();
        b.ouvrir(cible).unwrap();
        b.faire(Operation::ChercherModules);
        b.palinc(Action::Demarrer, &champs());
        // vers une place libre ; le bus direct ne connaît que les types 1 et 2
        let c = Champs { adresse: adresse.into(), ..champs() };
        if cible == Cible::ModulesCotapi {
            b.palinc(Action::Suivant, &c); // lecture du module, cases préremplies
        }
        let (_, maj) = b.palinc(Action::Suivant, &c);
        assert!(maj.confirmer.is_some(), "{}", b.journal());
        assert!(ecritures(&commandes(&b.ecrits.lock().unwrap())).is_empty(), "rien avant la confirmation");
        b.palinc(Action::Suivant, &Champs { confirme: true, ..c });
        let vues = ecritures(&commandes(&b.ecrits.lock().unwrap()));
        assert!(vues.contains(&attendue), "{cible:?} : {vues:02X?}\n{}", b.journal());
    }
}

/// Second verrou, au plus près du port : il tient même si un appel contourne le
/// service.
#[test]
fn verrou_bas_sans_le_service() {
    let horloge = Arc::new(HorlogeVirtuelle::new());
    let muet = || (Arc::default(), Arc::new(|_: Message| ()));
    let ouvrir = |p: &Panneau, cible: Cible| {
        let f = Espion { simule: Arc::new(FabriqueSimulee::pour(horloge.clone(), p)), ecrits: Arc::default(), reel: false };
        let (bauds, format) = if cible == Cible::Modules { (19200, "8N2") } else { (9600, "7E1") };
        (f.ouvrir(PORT_SIMULE, Format::lire(bauds, format, "").unwrap(), cible).unwrap(), f.ecrits)
    };
    let refuse = |e: std::io::Error| assert_eq!(e.to_string(), msg!("panneau.ecriture_bloquee").to_string());
    let p = lire(&valbourg());

    let (port, ecrits) = ouvrir(&p, Cible::ModulesCotapi);
    let (v, j) = muet();
    let l = Liaison::new(port, horloge.clone(), Duration::from_secs(1), v, j, false).unwrap();
    let mut m = ModulesCotapi::pour(&p, l, 20);
    for e in [
        Ecriture::Type { adresse: 0, valeur: 2 },
        Ecriture::Adresse { adresse: 0, nouvelle: 9 },
        Ecriture::Serie { adresse: 0, valeur: [1, 2, 3, 4] },
        Ecriture::Palette { adresse: 0, numero: 3 },
        Ecriture::OuvrirTable { adresse: 0 },
        Ecriture::Element { adresse: 0, n: 0, valeur: 1 },
    ] {
        refuse(m.ecrire(e).unwrap_err());
    }
    refuse(m.ecrire_table(0, &[0, 15]).unwrap_err());
    refuse(m.enregistrer_palette(0, 3).unwrap_err());
    refuse(m.question(&[PALETTE_VISIBLE, 0, 3]).unwrap_err());
    refuse(m.bouger(0x8D, 0).unwrap_err());
    assert!(ecrits.lock().unwrap().is_empty());
    m.lecture(LIRE_POSITION, 0).unwrap();
    m.aller(0, 5).unwrap();
    assert_eq!(ecrits.lock().unwrap().len(), 2, "lire et déplacer restent permis");

    let (port, ecrits) = ouvrir(&p, Cible::Modules);
    let (v, j) = muet();
    let mut bus = BusModules::new(port, horloge.clone(), v, j, false).unwrap();
    bus.ecritures = false;
    refuse(bus.changer_adresse(0, 9).unwrap_err());
    refuse(bus.calibration_debut(0).unwrap_err());
    refuse(bus.calibration_valider(0, 3).unwrap_err());
    assert!(ecrits.lock().unwrap().is_empty());
    bus.aller(0, 5).unwrap();
}

/// « Aller » hors Sierre : la position doit exister dans le module, d'après le
/// type qu'il donne.
#[test]
fn aller_limite_au_nombre_de_palettes_lu() {
    for cible in [Cible::ModulesCotapi, Cible::Modules] {
        let b = banc_de(Some(lire(&valbourg())), true);
        b.ouvrir(cible).unwrap();
        let aller = |adresse: &str, position: &str| {
            b.ecrits.lock().unwrap().clear();
            let c = Champs { adresse: adresse.into(), position_essai: position.into(), ..champs() };
            let message = b.palinc(Action::Aller, &c).0.message.map(|m| m.cle);
            let parti = commandes(&b.ecrits.lock().unwrap()).iter().any(|c| matches!(c, 0x80 | 0xC0));
            (message, parti)
        };
        let refus = |cle: &str| (Some(cle.to_owned()), false);
        assert_eq!(aller("0", "39"), (None, true), "{cible:?}"); // heure : 40 palettes
        assert_eq!(aller("0", "40"), refus("cotapi.position_hors_plage"));
        assert_eq!(aller("6", "61"), (None, true));
        assert_eq!(aller("6", "62"), refus("cotapi.position_hors_plage"));
        assert_eq!(aller("33", "1"), refus("panneau.module_non_lu"));
        assert!(!aller("x", "1").1);
    }
}

// ------------------------------------------------- durée de l'affichage, veille
/// 14:32 de `DEPART`, sur le port.
const TRAME_DEPART: &str = "01 12 30 32 30 02 0C 4F 22 20 20 20 20 20 3B 04";

fn minutes(n: u32) -> Duration {
    n * UNE_MINUTE
}

/// `veille` publiée par le service, sans la date : (minutes restantes, à la
/// minute près, ce qui suit, raison), ou ce que montre la veille.
#[derive(Debug, PartialEq)]
enum Vue {
    Aucune,
    Reste(i64, Veille, Option<String>),
    EnVeille(Veille, Option<String>),
}

fn reste(minutes: i64, ensuite: Veille) -> Vue {
    Vue::Reste(minutes, ensuite, None)
}

impl Banc {
    /// « Maintenir » coché, avec une durée et une veille.
    fn durer(&self, envoi_seul: bool, duree_min: u16, veille: Veille) {
        self.service.parametres(Parametres { envoi_seul, duree_min, veille, ..Parametres::default() });
        self.vider();
    }
    /// Attend que le fil série ait lu ses messages, sans avancer le temps.
    fn vider(&self) {
        self.service.tic();
    }
    fn minute_par_minute(&self, n: u64) {
        for _ in 0..n {
            self.passer(UNE_MINUTE);
        }
    }
    fn vue(&self) -> Vue {
        let cle = |r: Option<Message>| r.map(|m| m.cle);
        match self.service.etat().veille {
            None => Vue::Aucune,
            Some(EtatVeille::Compte { fin, ensuite, raison }) => {
                // questions et réponses prennent aussi du temps
                Vue::Reste((fin - self.horloge.epoque_ms() + 30_000).div_euclid(60_000), ensuite, cle(raison))
            }
            Some(EtatVeille::EnVeille { montre, raison }) => Vue::EnVeille(montre, cle(raison)),
        }
    }
    /// Connecté, durée réglée, `DEPART` envoyé à la main.
    fn affiche(envoi_seul: bool, duree_min: u16, veille: Veille) -> Banc {
        let b = banc();
        b.durer(envoi_seul, duree_min, veille);
        b.ouvrir(Cible::Tableau).unwrap();
        b.faire(afficher(&DEPART));
        b
    }
}

/// Règle 1, au-delà des 8 minutes du contrôleur : l'affichage est entretenu
/// jusqu'à l'échéance, puis le bleu part une fois. Ni les renvois ni les
/// questions ne repoussent l'échéance.
#[test]
fn duree_plus_longue_que_huit_minutes() {
    for envoi_seul in [true, false] {
        let b = Banc::affiche(envoi_seul, 20, Veille::Bleu);
        for passees in 0..20 {
            assert_eq!(b.vue(), reste(20 - passees, Veille::Bleu), "envoi seul : {envoi_seul}");
            assert!(b.affichages().iter().all(|t| t == TRAME_DEPART), "après {passees} min : {:?}", b.affichages());
            if passees == 9 {
                b.faire(Operation::LireEtat);
            }
            b.passer(UNE_MINUTE);
        }
        // le contrôleur n'est jamais resté 8 minutes sans rien recevoir
        let (affichages, questions) = (b.affichages(), b.questions());
        if envoi_seul {
            assert_eq!(affichages.len(), 1 + 6 + 1, "un renvoi toutes les 3 min : {affichages:?}");
        } else {
            assert_eq!(affichages.len(), 2);
            assert!(questions >= 19, "S0 chaque minute : {questions}");
        }
        assert_eq!(affichages.last().unwrap(), BLEU);
        assert_eq!(b.vue(), Vue::EnVeille(Veille::Bleu, None));
        assert_eq!(b.envois(), [(GenreEnvoi::Affichage, false), (GenreEnvoi::Bleu, false)]);
        assert!(b.journal().contains("Durée de l'affichage écoulée (20 min)"), "{}", b.journal());

        b.minute_par_minute(60);
        assert!(b.affichages()[affichages.len()..].iter().all(|t| t == BLEU), "{:?}", b.affichages());
        assert_eq!((b.vue(), b.envois().len()), (Vue::EnVeille(Veille::Bleu, None), 2));
    }
}

/// Règle 1 : la durée part de la fin de l'envoi, vérification comprise ; un
/// envoi refusé ne la relance pas, un nouvel envoi la relance.
#[test]
fn le_compte_part_a_la_fin_de_l_envoi_et_repart_au_suivant() {
    let b = banc();
    b.durer(false, 10, Veille::Bleu);
    b.ouvrir(Cible::Tableau).unwrap();
    assert_eq!(b.vue(), Vue::Aucune, "rien d'envoyé");
    let avant = b.horloge.maintenant();
    let pendant = Arc::new(Mutex::new(None));
    let garde = pendant.clone();
    *b.sortie.rappel.lock().unwrap() = Some(Box::new(move |texte, s| {
        if texte.starts_with("Vérification dans") {
            *garde.lock().unwrap() = Some(s.etat().veille);
        }
    }));
    // la seconde fois, le compte de la première ne se voit plus
    for _ in 0..2 {
        b.faire(Operation::Afficher { positions: DEPART.to_vec(), verifier: true, delai: 13 });
        assert_eq!(pendant.lock().unwrap().take(), Some(None), "{}", b.journal());
    }
    assert!(b.horloge.maintenant() - avant >= Duration::from_secs(26));
    let fin = b.horloge.epoque_ms() + 600_000;
    assert_eq!(b.service.etat().veille, Some(EtatVeille::Compte { fin, ensuite: Veille::Bleu, raison: None }));

    b.minute_par_minute(6);
    b.service.executer(afficher(&[0; 3])).unwrap_err();
    assert_eq!(b.vue(), reste(4, Veille::Bleu), "envoi refusé : l'affichage n'a pas changé");
    b.faire(afficher(&DEPART));
    b.faire(afficher(&DEPART));
    assert_eq!(b.vue(), reste(10, Veille::Bleu));
    b.minute_par_minute(9);
    assert!(!b.affichages().contains(&BLEU.to_owned()));
    b.passer(UNE_MINUTE);
    assert_eq!(b.affichages().last().unwrap(), BLEU);
    // un envoi termine la veille
    b.faire(afficher(&DEPART));
    assert_eq!(b.vue(), reste(10, Veille::Bleu));
}

/// Règle 2 : BLEU et BINI mis à la main n'ont pas de durée.
#[test]
fn bleu_et_bini_a_la_main_sans_limite() {
    for (op, trame) in [(Operation::Bini, BINI), (Operation::Effacer, BLEU)] {
        // la veille serait l'autre : un compte se verrait
        let veille = if trame == BINI { Veille::Bleu } else { Veille::Bini };
        let b = Banc::affiche(true, 5, veille);
        b.minute_par_minute(2);
        b.faire(op);
        assert_eq!(b.vue(), Vue::Aucune);
        b.durer(true, 6, veille); // durée changée : toujours pas de compte
        b.minute_par_minute(120);
        assert!(b.affichages()[1..].iter().all(|t| t == trame), "{:?}", b.affichages());
        assert_eq!((b.vue(), b.envois().len()), (Vue::Aucune, 2));
    }
}

/// Règles 3 et 3 bis : le compte d'un affichage à la main continue jusqu'au
/// premier envoi du suivi, puis plus de durée ; à l'arrêt du suivi, elle part si
/// un affichage est là.
#[test]
fn pas_de_duree_pendant_le_suivi() {
    // un suivi arrêté sans avoir rien envoyé ne touche pas au compte
    let b = Banc::affiche(true, 7, Veille::Bleu);
    b.minute_par_minute(4);
    b.service.liberer_suivi();
    b.vider();
    assert_eq!(b.vue(), reste(3, Veille::Bleu));

    // un train du suivi
    b.service.executer_suivi(afficher(&DEPART), b.service.jeton()).unwrap();
    b.minute_par_minute(30);
    assert_eq!((b.vue(), b.affichages().last().unwrap().as_str()), (Vue::Aucune, TRAME_DEPART));
    b.service.liberer_suivi();
    b.vider();
    b.minute_par_minute(6);
    assert_eq!(b.vue(), reste(1, Veille::Bleu));
    b.passer(UNE_MINUTE);
    assert_eq!((b.vue(), b.affichages().last().unwrap().as_str()), (Vue::EnVeille(Veille::Bleu, None), BLEU));

    // son BINI et son bleu restent
    for (op, trame) in [(Operation::Bini, BINI), (Operation::Effacer, BLEU)] {
        b.service.executer_suivi(op, b.service.jeton()).unwrap();
        b.service.liberer_suivi();
        b.minute_par_minute(30);
        assert_eq!((b.vue(), b.affichages().last().unwrap().as_str()), (Vue::Aucune, trame));
    }

    // un envoi à la main arrête le suivi, qui ne le dit qu'après : le compte
    // de cet envoi n'en repart pas
    b.service.executer_suivi(afficher(&DEPART), b.service.jeton()).unwrap();
    b.faire(afficher(&DEPART));
    b.minute_par_minute(2);
    b.service.liberer_suivi();
    b.vider();
    assert_eq!(b.vue(), reste(5, Veille::Bleu));
}

/// Règle 4 : la veille BINI est celle du bouton, à l'octet, et sans limite,
/// même si « Maintenir » est décoché ensuite.
#[test]
fn veille_bini_comme_le_bouton_et_sans_limite() {
    for envoi_seul in [true, false] {
        let b = Banc::affiche(envoi_seul, 5, Veille::Bini);
        assert_eq!(b.vue(), reste(5, Veille::Bini));
        b.minute_par_minute(5);
        assert_eq!(b.affichages().last().unwrap(), BINI);
        assert_eq!(b.vue(), Vue::EnVeille(Veille::Bini, None));
        assert_eq!(b.sortie.envois.lock().unwrap()[1], Envoi {
            genre: GenreEnvoi::Bini,
            suivi: false,
            positions: vec![39, 61, 39, 61, 61, 61, 3, 1],
        });
        b.regler(envoi_seul, false);
        let n = (b.affichages().len(), b.questions());
        b.minute_par_minute(60);
        assert!(b.affichages()[n.0..].iter().all(|t| t == BINI));
        if envoi_seul {
            assert_eq!(b.affichages().len(), n.0 + 20);
        } else {
            assert_eq!(b.questions(), n.1 + 60);
        }
        assert_eq!(b.vue(), Vue::EnVeille(Veille::Bini, None));
        b.faire(Operation::Effacer);
        assert_eq!(b.vue(), Vue::Aucune);
    }
}

/// Règle 4 : BINI absent, inconnu ou obsolète : bleu, avec la raison, annoncée
/// dès le compte. Jamais une autre palette.
#[test]
fn veille_bini_impossible_au_bleu() {
    let mut sans_bini = valbourg();
    sans_bini["bini"] = serde_json::json!([]);
    let sans_textes = Arc::new(Panneau::generique("P5v(3)", "Aarau", Some("4")).unwrap());
    let cas = [
        (Panneau::sierre().clone(), "affichage.bini_obsolete"),
        (lire(&sans_bini), "affichage.bini_absent"),
        (sans_textes, "affichage.bini_sans_textes"),
    ];
    for (panneau, raison) in cas {
        let b = banc_de(Some(panneau.clone()), true);
        b.service.confirmer_ordre();
        if panneau.est_sierre() {
            b.service.definir_obsolete("via2", 3, Some(true)).unwrap();
        }
        b.durer(true, 5, Veille::Bini);
        b.ouvrir(Cible::Tableau).unwrap();
        let mut positions = panneau.neutres();
        positions[0] = 14;
        b.faire(afficher(&positions));
        assert_eq!(b.vue(), Vue::Reste(5, Veille::Bleu, Some(raison.into())));
        b.minute_par_minute(5);
        let dernier = b.sortie.envois.lock().unwrap().last().cloned().unwrap();
        assert_eq!(dernier, Envoi { genre: GenreEnvoi::Bleu, suivi: false, positions: panneau.neutres() });
        assert_eq!(b.vue(), Vue::EnVeille(Veille::Bleu, Some(raison.into())));
        let journal = b.sortie.journal.lock().unwrap().clone();
        assert!(journal.iter().any(|(l, n)| l.starts_with("Veille au BLEU à la place de BINI : ") && *n == Niveau::Alerte), "{journal:?}");
        assert!(journal.iter().all(|(_, n)| *n != Niveau::Erreur), "{journal:?}");
    }

    // la palette change pendant le compte : ce qui suivra aussi, la fin non
    let b = Banc::affiche(true, 5, Veille::Bini);
    b.passer(UNE_MINUTE);
    b.service.definir_obsolete("via2", 3, Some(true)).unwrap();
    b.vider();
    assert_eq!(b.vue(), Vue::Reste(4, Veille::Bleu, Some("affichage.bini_obsolete".into())));
    b.service.retablir_obsoletes().unwrap();
    b.vider();
    assert_eq!(b.vue(), reste(4, Veille::Bini));
}

/// Règle 5 : le PC se réveille longtemps après l'échéance, le renvoi du
/// maintien est dû lui aussi. L'affichage périmé ne repart pas, même si le
/// contrôleur a redémarré entre-temps et le réclame.
#[test]
fn reveil_du_pc_longtemps_apres_l_echeance() {
    for envoi_seul in [true, false] {
        let b = Banc::affiche(envoi_seul, 20, Veille::Bini);
        b.minute_par_minute(1);
        let avant = b.affichages();
        b.cotapi.appareil().break_recu(Duration::from_millis(250)); // S0 = PF : « renvoyez »
        b.passer(minutes(10 * 60));
        assert_eq!(b.affichages()[avant.len()..], [BINI], "envoi seul : {envoi_seul}");
        assert_eq!(b.vue(), Vue::EnVeille(Veille::Bini, None));
        b.minute_par_minute(10);
        assert!(!b.affichages()[avant.len()..].contains(&TRAME_DEPART.to_owned()));
    }
}

/// Règle 6 : l'échéance tombe pendant une opération, la veille part juste après.
#[test]
fn veille_apres_l_operation_en_cours() {
    let b = Banc::affiche(false, 5, Veille::Bleu);
    b.minute_par_minute(4);
    let horloge = b.horloge.clone();
    let pendant = Arc::new(Mutex::new(None));
    let garde = pendant.clone();
    *b.sortie.rappel.lock().unwrap() = Some(Box::new(move |texte, s| {
        if texte.starts_with("Lecture de l'état") {
            horloge.avancer(minutes(3));
            *garde.lock().unwrap() = Some(s.etat().occupe);
        }
    }));
    b.faire(Operation::LireEtat);
    assert_eq!(pendant.lock().unwrap().take(), Some(true));
    // sans tic : le fil série s'en charge dès que l'opération est finie
    let depuis = std::time::Instant::now();
    while b.vue() != Vue::EnVeille(Veille::Bleu, None) {
        assert!(depuis.elapsed() < Duration::from_secs(10), "{}", b.journal());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(b.affichages(), [TRAME_DEPART, BLEU]);
    assert!(!b.service.etat().occupe && b.service.etat().connecte);
    let journal = b.journal();
    assert!(journal.find("Lecture de l'état").unwrap() < journal.find("Durée de l'affichage écoulée").unwrap());
}

/// Règle 6 : déconnexion juste avant l'échéance, changement de tableau, passage
/// aux modules : compte annulé, et l'affichage n'est pas repris ensuite.
#[test]
fn deconnexion_juste_avant_l_echeance() {
    for suite in [Cible::Tableau, Cible::Modules, Cible::ModulesCotapi] {
        // un autre tableau choisi ; la limite retirée avant la reconnexion
        for (autre, retiree) in [(false, false), (false, true), (true, false)] {
            let b = Banc::affiche(false, 5, Veille::Bini);
            b.minute_par_minute(4);
            b.passer(Duration::from_secs(59));
            b.faire(Operation::Deconnecter);
            assert_eq!(b.vue(), Vue::Aucune);
            if autre {
                b.service.choisir_panneau(lire(&valbourg())).unwrap();
            }
            if retiree {
                b.durer(false, 0, Veille::Bini);
            }
            b.passer(UNE_MINUTE);
            b.ouvrir(suite).unwrap();
            b.cotapi.appareil().break_recu(Duration::from_millis(250));
            b.minute_par_minute(30);
            // sans limite, les questions reprennent : S0 demande un renvoi
            b.durer(false, 0, Veille::Bini);
            b.minute_par_minute(5);
            // un autre tableau : un autre contrôleur simulé, qui n'a rien reçu
            let recus = if autre { vec![] } else { vec![TRAME_DEPART.to_owned()] };
            assert_eq!((b.affichages(), b.vue()), (recus, Vue::Aucune), "{suite:?}, {autre}, {retiree}");
        }
    }
}

/// S0, la question du maintien.
const S0: &str = "01 12 30 32 30 13 53 30 04";

impl Banc {
    /// Ce qui sort du port, minute par minute.
    fn trafic(&self, minutes: usize) -> Vec<Vec<String>> {
        self.ecrits.lock().unwrap().clear();
        let ecrits = || std::mem::take(&mut *self.ecrits.lock().unwrap()).iter().map(|t| hexa(t)).collect();
        (0..minutes).map(|_| { self.passer(UNE_MINUTE); ecrits() }).collect()
    }
    fn suivi(&self, op: Operation) {
        self.service.executer_suivi(op, self.service.jeton()).unwrap();
    }
    fn reconnecter(&self) {
        self.faire(Operation::Deconnecter);
        self.ouvrir(Cible::Tableau).unwrap();
    }
}

/// Règle 6 bis : avec une durée, rien n'entretient ce que l'application n'a pas
/// envoyé sur cette liaison ; le contrôleur le met au bleu après 8 minutes. À la
/// première connexion comme après une reconnexion, même après « Lire l'état ».
#[test]
fn une_duree_n_entretient_pas_l_affichage_d_avant() {
    for envoi_seul in [true, false] {
        for deja_envoye in [Some(afficher(&DEPART)), Some(Operation::Effacer), Some(Operation::Bini), None] {
            let b = banc();
            b.durer(envoi_seul, 30, Veille::Bini);
            b.ouvrir(Cible::Tableau).unwrap();
            let cas = format!("envoi seul : {envoi_seul}, avant : {deja_envoye:?}");
            if let Some(op) = deja_envoye {
                b.faire(op);
                b.passer(UNE_MINUTE);
                b.reconnecter();
            }
            assert_eq!(b.trafic(60), vec![Vec::<String>::new(); 60], "{cas}");
            assert_eq!(b.vue(), Vue::Aucune, "{cas}");
            // la question posée à la main part, et reste seule
            b.faire(Operation::LireEtat);
            assert_eq!(b.trafic(60), vec![Vec::<String>::new(); 60], "{cas}");
            // un envoi refusé n'est pas un envoi
            b.service.executer(afficher(&[0; 3])).unwrap_err();
            assert_eq!(b.trafic(10).concat(), Vec::<String>::new(), "{cas}");

            // un nouvel envoi : maintien et compte repartent
            b.faire(afficher(&DEPART));
            assert_eq!(b.vue(), reste(30, Veille::Bini));
            let trafic = b.trafic(29).concat();
            let attendu = if envoi_seul { vec![TRAME_DEPART; 9] } else { vec![S0; 29] };
            assert_eq!(trafic, attendu, "{cas}");
            b.passer(UNE_MINUTE);
            assert_eq!(b.vue(), Vue::EnVeille(Veille::Bini, None));
        }
    }
}

/// Règle 6 bis, l'envers : tout ce que l'application a envoyé est entretenu
/// exactement comme sans durée. Même scénario avec 0 et avec 1440 minutes (qui
/// ne s'écoulent pas ici) : mêmes octets, à la même minute.
#[test]
fn une_duree_ne_coupe_pas_le_maintien_d_un_affichage_voulu() {
    type Scenario = (&'static str, fn(&Banc));
    let scenarios: [Scenario; 12] = [
        ("affichage", |b| b.faire(afficher(&DEPART))),
        ("affichage, puis « Lire l'état »", |b| {
            b.faire(afficher(&DEPART));
            b.passer(UNE_MINUTE);
            b.faire(Operation::LireEtat);
        }),
        ("BLEU à la main", |b| b.faire(Operation::Effacer)),
        ("affichage, puis BLEU", |b| {
            b.faire(afficher(&DEPART));
            b.faire(Operation::Effacer);
        }),
        ("BINI à la main", |b| b.faire(Operation::Bini)),
        ("affichage, puis réinitialisation", |b| {
            b.faire(afficher(&DEPART));
            b.faire(Operation::Reinitialiser);
        }),
        ("suivi en cours, train", |b| b.suivi(afficher(&DEPART))),
        ("suivi en cours, bleu", |b| b.suivi(Operation::Effacer)),
        ("suivi en cours, BINI", |b| b.suivi(Operation::Bini)),
        ("suivi arrêté, train", |b| {
            b.suivi(afficher(&DEPART));
            b.service.liberer_suivi();
        }),
        ("suivi arrêté, bleu", |b| {
            b.suivi(Operation::Effacer);
            b.service.liberer_suivi();
        }),
        ("reconnexion pendant le suivi", |b| {
            b.suivi(afficher(&DEPART));
            b.reconnecter();
            b.suivi(afficher(&DEPART));
        }),
    ];
    for envoi_seul in [true, false] {
        for (nom, scenario) in scenarios {
            let [sans, avec] = [0, 1440].map(|duree| {
                let b = banc();
                b.durer(envoi_seul, duree, Veille::Bini);
                b.ouvrir(Cible::Tableau).unwrap();
                scenario(&b);
                b.vider();
                b.trafic(60)
            });
            assert_eq!(avec, sans, "{nom}, envoi seul : {envoi_seul}");
            // et c'est bien entretenu ; BLEU seul n'en a pas besoin en envoi seul
            let parties = avec.concat().len();
            let attendues = match (envoi_seul, nom) {
                (true, "BLEU à la main") => 0,
                (true, _) => 20,
                (false, "affichage, puis réinitialisation") => 61, // S0, et le renvoi demandé
                (false, _) => 60,
            };
            assert_eq!(parties, attendues, "{nom}, envoi seul : {envoi_seul}");
        }
    }
}

/// La veille affichée est entretenue elle aussi, BLEU comme BINI.
#[test]
fn la_veille_est_entretenue() {
    for envoi_seul in [true, false] {
        for (veille, trame) in [(Veille::Bleu, BLEU), (Veille::Bini, BINI)] {
            let b = Banc::affiche(envoi_seul, 5, veille);
            b.minute_par_minute(5);
            assert_eq!(b.vue(), Vue::EnVeille(veille, None));
            let attendu = if envoi_seul { vec![trame; 20] } else { vec![S0; 60] };
            assert_eq!(b.trafic(60).concat(), attendu, "{veille:?}");
            // après une reconnexion, elle vient d'avant : plus rien
            b.reconnecter();
            assert_eq!(b.trafic(20).concat(), Vec::<String>::new(), "{veille:?}");
        }
    }
}

/// Changer la durée ne déplace pas le maintien : des chiffres tapés toutes les
/// deux minutes ne laissent pas le contrôleur sans dialogue. Sans envoi sur
/// cette liaison, passer à 0 reprend le comportement sans limite, et en sortir
/// l'arrête.
#[test]
fn changer_la_duree_ne_deplace_pas_le_maintien() {
    let b = Banc::affiche(true, 60, Veille::Bleu);
    b.ecrits.lock().unwrap().clear();
    for i in 0..15 {
        b.passer(minutes(2));
        b.durer(true, 61 + i, Veille::Bleu);
    }
    // vu toutes les 2 min : un renvoi toutes les 4 min au plus tard
    assert_eq!(b.ecrits.lock().unwrap().len(), 7);
    assert!(b.ecrits.lock().unwrap().iter().all(|t| hexa(t) == TRAME_DEPART));

    for envoi_seul in [true, false] {
        let b = Banc::affiche(envoi_seul, 0, Veille::Bleu);
        b.reconnecter();
        let sans_limite = if envoi_seul { 0 } else { 5 };
        assert_eq!(b.trafic(5).concat().len(), sans_limite, "comme aujourd'hui");
        b.durer(envoi_seul, 10, Veille::Bleu);
        assert_eq!(b.trafic(20).concat(), Vec::<String>::new());
        b.durer(envoi_seul, 0, Veille::Bleu);
        let trafic = b.trafic(5).concat();
        assert_eq!(trafic.len(), sans_limite);
        assert!(trafic.iter().all(|t| t == S0), "aucun affichage : {trafic:?}");
    }
}

/// Règle 6 : liaison perdue, avant l'échéance (au maintien) ou au moment
/// d'envoyer la veille.
#[test]
fn liaison_perdue_pendant_le_compte() {
    for (duree, passees) in [(20, 3), (2, 2)] {
        let b = Banc::affiche(true, duree, Veille::Bini);
        b.cotapi.debrancher();
        b.minute_par_minute(passees);
        let e = b.service.etat();
        assert_eq!((e.connecte, e.occupe, e.veille), (false, false, None), "{}", b.journal());
        assert!(b.journal().contains("Liaison série perdue"), "{}", b.journal());
        assert_eq!(b.journal().contains("Durée de l'affichage écoulée"), duree == 2);
        b.minute_par_minute(30);
        assert_eq!((b.vue(), b.envois().len()), (Vue::Aucune, 1));
    }
}

/// Règle 7 : la durée changée repart de maintenant, 0 l'annule ; la veille
/// changée ne relance rien ; les mêmes réglages renvoyés non plus.
#[test]
fn changer_la_duree_ou_la_veille() {
    let b = Banc::affiche(true, 60, Veille::Bleu);
    b.minute_par_minute(50);
    let envois = b.affichages().len();
    // « 5 », puis « 50 » : plus court que le temps déjà passé
    b.durer(true, 5, Veille::Bleu);
    assert_eq!(b.vue(), reste(5, Veille::Bleu));
    b.durer(true, 50, Veille::Bleu);
    assert_eq!((b.vue(), b.affichages().len()), (reste(50, Veille::Bleu), envois));
    b.passer(UNE_MINUTE);
    b.durer(true, 50, Veille::Bini);
    assert_eq!(b.vue(), reste(49, Veille::Bini));
    b.durer(true, 50, Veille::Bini);
    b.durer(false, 50, Veille::Bini); // liaison avec relecture : sans rapport
    assert_eq!(b.vue(), reste(49, Veille::Bini));

    b.durer(false, 0, Veille::Bini);
    assert_eq!(b.vue(), Vue::Aucune);
    b.minute_par_minute(120);
    b.durer(false, 5, Veille::Bini);
    assert_eq!((b.vue(), b.envois().len()), (reste(5, Veille::Bini), 1), "limite posée après coup");
    // « Maintenir » décoché : le contrôleur décide ; recoché avant les 8 minutes :
    // repart de maintenant
    b.passer(UNE_MINUTE);
    b.service.parametres(Parametres { envoi_seul: false, maintenir: false, duree_min: 5, veille: Veille::Bini, ..Parametres::default() });
    b.minute_par_minute(6);
    assert_eq!((b.vue(), b.envois().len()), (Vue::Aucune, 1));
    b.durer(false, 5, Veille::Bini);
    assert_eq!(b.vue(), reste(5, Veille::Bini));

    // en veille : la durée et la veille ne changent rien au tableau
    b.minute_par_minute(5);
    b.durer(false, 9, Veille::Bleu);
    b.minute_par_minute(30);
    assert_eq!((b.vue(), b.envois().len()), (Vue::EnVeille(Veille::Bini, None), 2));
}

/// « Maintenir » décoché : la durée et la veille ne s'appliquent pas.
#[test]
fn sans_maintien_pas_de_duree() {
    let b = banc();
    b.service.parametres(Parametres { maintenir: false, duree_min: 5, veille: Veille::Bini, ..Parametres::default() });
    b.ouvrir(Cible::Tableau).unwrap();
    b.faire(afficher(&DEPART));
    b.minute_par_minute(30);
    assert_eq!((b.affichages(), b.vue()), (vec![TRAME_DEPART.to_owned()], Vue::Aucune));
}

/// L'adresse changée pendant le compte : renvois, questions du maintien et
/// veille vont au tableau qui montre l'affichage, au-delà des 8 minutes du
/// contrôleur. La nouvelle adresse sert au clic suivant.
#[test]
fn la_veille_part_a_l_adresse_de_l_affichage() {
    for envoi_seul in [true, false] {
        let b = Banc::affiche(envoi_seul, 20, Veille::Bini);
        b.service.parametres(Parametres { envoi_seul, adresse: 21, duree_min: 20, veille: Veille::Bini, ..Parametres::default() });
        let mut trafic = b.trafic(50);
        assert_eq!(b.vue(), Vue::EnVeille(Veille::Bini, None));
        let muettes = trafic.iter().map(Vec::is_empty).collect::<Vec<_>>();
        assert!(!muettes.windows(4).any(|m| m.iter().all(|vide| *vide)), "jamais 4 min sans dialogue : {trafic:?}");
        assert!(trafic.concat().iter().all(|t| t.starts_with("01 12 30 32 30 ")), "envoi seul : {envoi_seul}, {trafic:?}");
        assert_eq!(b.affichages().last().unwrap(), BINI);
        b.ecrits.lock().unwrap().clear();
        b.faire(Operation::LireEtat);
        b.faire(afficher(&DEPART));
        trafic = b.trafic(3);
        assert!(trafic.concat().iter().all(|t| t.starts_with("01 12 30 32 31 ")), "{trafic:?}");
    }
}

/// « Maintenir » décoché plus de 8 minutes : le contrôleur a pu mettre le
/// tableau au bleu. Recoché, ni compte ni renvoi avant un nouvel envoi, même si
/// le contrôleur réclame le texte.
#[test]
fn maintenir_recoche_apres_le_bleu_du_controleur() {
    let decocher = |b: &Banc, envoi_seul, duree_min| {
        b.service.parametres(Parametres { envoi_seul, maintenir: false, duree_min, ..Parametres::default() });
        b.vider();
    };
    for envoi_seul in [true, false] {
        for duree in [0, 30] {
            for reconnecte in [false, true] {
                let cas = format!("envoi seul : {envoi_seul}, durée {duree}, reconnecté : {reconnecte}");
                let b = Banc::affiche(envoi_seul, duree, Veille::Bleu);
                decocher(&b, envoi_seul, duree);
                assert_eq!(b.vue(), Vue::Aucune, "{cas}");
                if reconnecte {
                    b.faire(Operation::Deconnecter);
                }
                b.minute_par_minute(60);
                if reconnecte {
                    b.ouvrir(Cible::Tableau).unwrap(); // les questions ne ramènent pas l'affichage
                }
                b.faire(Operation::LireEtat);
                b.cotapi.appareil().break_recu(Duration::from_millis(250)); // S0 = PF : « renvoyez »
                b.durer(envoi_seul, duree, Veille::Bleu);
                assert_eq!(b.vue(), Vue::Aucune, "{cas}");
                b.minute_par_minute(30);
                assert_eq!((b.affichages().len(), b.vue()), (1, Vue::Aucune), "{cas}");
                assert_eq!(b.journal().contains("a pu passer au bleu"), !reconnecte, "{cas}\n{}", b.journal());
                b.faire(afficher(&DEPART));
                let attendue = if duree == 0 { Vue::Aucune } else { reste(30, Veille::Bleu) };
                assert_eq!(b.vue(), attendue, "{cas}");
                b.minute_par_minute(3);
                assert_eq!(b.affichages().len(), if envoi_seul { 3 } else { 2 }, "{cas}");
            }

            // moins de 8 minutes : toujours là, et entretenu avant la huitième ;
            // le temps passé avec le maintien ne compte pas
            let b = Banc::affiche(envoi_seul, duree, Veille::Bleu);
            b.minute_par_minute(21);
            decocher(&b, envoi_seul, duree);
            b.minute_par_minute(5);
            b.faire(Operation::LireEtat); // un dialogue : 8 minutes de plus
            b.minute_par_minute(6);
            b.passer(Duration::from_secs(50));
            b.durer(envoi_seul, duree, Veille::Bleu);
            assert_eq!(b.vue(), if duree == 0 { Vue::Aucune } else { reste(30, Veille::Bleu) });
            b.ecrits.lock().unwrap().clear();
            b.passer(Duration::from_secs(45));
            let entretien = if envoi_seul { TRAME_DEPART } else { S0 };
            let ecrits: Vec<String> = b.ecrits.lock().unwrap().iter().map(|t| hexa(t)).collect();
            assert_eq!(ecrits, [entretien], "envoi seul : {envoi_seul}, durée {duree}");
            assert!(!b.journal().contains("a pu passer au bleu"), "{}", b.journal());
        }
        // un BINI est tenu même décoché : rien à oublier
        let b = Banc::affiche(envoi_seul, 0, Veille::Bleu);
        b.faire(Operation::Bini);
        decocher(&b, envoi_seul, 0);
        b.minute_par_minute(60);
        b.durer(envoi_seul, 0, Veille::Bleu);
        let attendu = if envoi_seul { vec![BINI; 10] } else { vec![S0; 30] };
        assert_eq!(b.trafic(30).concat(), attendu);
    }
    // même si le tableau a été muet plus de 8 minutes : il revient avec lui
    let b = Banc::affiche(false, 0, Veille::Bleu);
    b.faire(Operation::Bini);
    decocher(&b, false, 0);
    b.cotapi.appareil().adresse = 33;
    b.minute_par_minute(20);
    b.durer(false, 0, Veille::Bleu);
    b.cotapi.appareil().adresse = ADRESSE_DEFAUT;
    b.cotapi.appareil().break_recu(Duration::from_millis(250));
    b.minute_par_minute(2);
    assert_eq!(b.affichages(), [TRAME_DEPART, BINI, BINI]);
}

/// Une durée est choisie après une déconnexion ou une reconnexion, puis remise à
/// « Sans limite » : l'affichage de la liaison précédente ne revient pas, même
/// si le contrôleur le réclame.
#[test]
fn une_duree_fait_oublier_l_affichage_d_avant() {
    for avant_la_connexion in [true, false] {
        for apres in [1, 20] {
            let b = Banc::affiche(false, 0, Veille::Bleu);
            b.faire(Operation::Deconnecter);
            if avant_la_connexion {
                b.durer(false, 30, Veille::Bleu);
            }
            b.passer(UNE_MINUTE);
            b.ouvrir(Cible::Tableau).unwrap();
            b.durer(false, 30, Veille::Bleu);
            b.minute_par_minute(apres);
            b.cotapi.appareil().break_recu(Duration::from_millis(250));
            b.durer(false, 0, Veille::Bleu);
            b.minute_par_minute(10);
            assert_eq!((b.affichages().len(), b.vue()), (1, Vue::Aucune), "{avant_la_connexion}, {apres} min");
        }
    }
    // un bleu à la main, sans compte
    let b = banc();
    b.durer(false, 30, Veille::Bini);
    b.ouvrir(Cible::Tableau).unwrap();
    b.faire(Operation::Effacer);
    b.reconnecter();
    b.cotapi.appareil().break_recu(Duration::from_millis(250));
    b.durer(false, 0, Veille::Bini);
    b.minute_par_minute(10);
    assert_eq!(b.affichages(), [BLEU]);
}

/// Un clic pendant l'envoi de la veille ou du maintien attend sa fin, au lieu
/// d'être refusé.
#[test]
fn clic_pendant_un_envoi_du_fil() {
    // (ligne écrite pendant l'envoi, minutes avant lui)
    let autre = [15, 2, 39, 61, 61, 61, 61, 26];
    let trame = hexa(&Panneau::sierre().message(ADRESSE_DEFAUT, &autre).unwrap());
    for (ligne, duree) in [("Durée de l'affichage écoulée", 2), ("Maintien : affichage renvoyé", 60)] {
        for deconnecter in [false, true] {
            let clic = move || if deconnecter { Operation::Deconnecter } else { afficher(&autre) };
            let b = Banc::affiche(true, duree, Veille::Bleu);
            let fait = Arc::new(Mutex::new(None));
            let garde = fait.clone();
            *b.sortie.rappel.lock().unwrap() = Some(Box::new(move |texte, s| {
                if texte.starts_with(ligne) && garde.lock().unwrap().is_none() {
                    let (service, avant) = (s.clone(), s.jeton());
                    *garde.lock().unwrap() = Some(std::thread::spawn(move || service.executer(clic())));
                    while s.jeton() == avant {
                        std::thread::yield_now(); // le clic a bien eu lieu pendant l'envoi
                    }
                    std::thread::sleep(Duration::from_millis(50)); // le temps d'un refus
                }
            }));
            b.minute_par_minute(3);
            let r = fait.lock().unwrap().take().expect(ligne).join().unwrap();
            r.unwrap_or_else(|e| panic!("{ligne} : {e}\n{}", b.journal()));
            let e = b.service.etat();
            assert_eq!((e.connecte, e.occupe), (!deconnecter, false));
            let attendu = match (deconnecter, duree) {
                (false, _) => trame.as_str(), // l'envoi demandé l'emporte
                (true, 2) => BLEU,
                (true, _) => TRAME_DEPART,
            };
            assert_eq!(b.affichages().last().unwrap(), attendu);
        }
    }
}

/// L'horloge du PC corrigée pendant le compte : l'heure annoncée suit, la durée
/// ne change pas.
#[test]
fn horloge_du_pc_corrigee_pendant_le_compte() {
    let b = Banc::affiche(true, 30, Veille::Bleu);
    b.passer(UNE_MINUTE);
    for ecart in [3_600_000, -3_600_000, -5_000] {
        b.horloge.corriger(ecart);
        b.passer(Duration::from_secs(1));
        assert_eq!(b.vue(), reste(29, Veille::Bleu), "corrigée de {ecart} ms");
    }
    b.minute_par_minute(28);
    assert_eq!(b.vue(), reste(1, Veille::Bleu));
    b.passer(UNE_MINUTE);
    assert_eq!(b.vue(), Vue::EnVeille(Veille::Bleu, None));
}

/// 0, le défaut : ce qui sort du port est ce que la 0.7.0 envoyait, octet pour
/// octet et à la même minute, quelle que soit la veille choisie.
#[test]
fn sans_limite_rien_ne_change() {
    assert_eq!(Parametres::default().duree_min, 0);
    for envoi_seul in [true, false] {
        for veille in [Veille::Bleu, Veille::Bini] {
            let b = Banc::affiche(envoi_seul, 0, veille);
            b.ecrits.lock().unwrap().clear();
            for minute in 1..=600 {
                b.passer(UNE_MINUTE);
                let ecrits: Vec<String> = std::mem::take(&mut *b.ecrits.lock().unwrap()).iter().map(|t| hexa(t)).collect();
                match (envoi_seul, minute % 3) {
                    (true, 0) => assert_eq!(ecrits, [TRAME_DEPART], "minute {minute}"),
                    (true, _) => assert!(ecrits.is_empty(), "minute {minute} : {ecrits:?}"),
                    // S0 seulement
                    (false, _) => assert_eq!(ecrits, ["01 12 30 32 30 13 53 30 04"], "minute {minute}"),
                }
            }
            assert_eq!((b.vue(), b.envois().len()), (Vue::Aucune, 1));
        }
    }
}

/// Le contrat avec l'interface (INTERFACES_0.8.0.md, § 10).
#[test]
fn forme_des_reglages_et_de_l_etat() {
    use serde_json::json;
    let ancien: Parametres = serde_json::from_value(json!({ "envoi_seul": true, "maintenir": true, "adresse": 20 })).unwrap();
    assert_eq!(ancien, Parametres::default());
    let p: Parametres =
        serde_json::from_value(json!({ "envoi_seul": true, "maintenir": true, "adresse": 20, "duree_min": 1440, "veille": "bini" })).unwrap();
    assert_eq!((p.duree_min, p.veille), (1440, Veille::Bini));
    // sans durée : l'état d'avant, sans champ de plus
    let etat = serde_json::to_value(EtatService::default()).unwrap();
    assert!(etat.get("veille").is_none(), "{etat}");
    let vue = |v| serde_json::to_value(EtatService { veille: Some(v), ..EtatService::default() }).unwrap()["veille"].clone();
    assert_eq!(
        vue(EtatVeille::Compte { fin: 1_798_493_280_000, ensuite: Veille::Bini, raison: None }),
        json!({ "etat": "compte", "fin": 1_798_493_280_000_i64, "ensuite": "bini", "raison": null })
    );
    assert_eq!(
        vue(EtatVeille::EnVeille { montre: Veille::Bleu, raison: Some(msg!("affichage.bini_absent")) }),
        json!({ "etat": "en_veille", "montre": "bleu", "raison": { "cle": "affichage.bini_absent" } })
    );
}

// ------------------------------------------- relecture après BINI, bleu, suivi
impl Banc {
    fn verifier_apres(&self, envoi_seul: bool, verification: Option<u32>) {
        self.service.parametres(Parametres { envoi_seul, maintenir: false, verification, ..Parametres::default() });
        self.vider();
    }
    fn relus(&self) -> Vec<Option<Vec<Option<i32>>>> {
        self.sortie.relus.lock().unwrap().clone()
    }
    fn dernier_envoi(&self) -> Vec<i32> {
        self.sortie.envois.lock().unwrap().last().unwrap().positions.clone()
    }
}

/// BINI, le bleu et un train du suivi sont relus après « Vérifier après »,
/// comme « Envoyer » ; en attendant, le port reste libre.
#[test]
fn bini_bleu_et_suivi_relus_apres_le_delai() {
    let b = banc();
    b.verifier_apres(false, Some(12));
    b.ouvrir(Cible::Tableau).unwrap();
    let suivi = |op: Operation| b.service.executer_suivi(op, b.service.jeton()).unwrap();
    let envois: [&dyn Fn(); 5] = [
        &|| b.faire(Operation::Bini),
        &|| b.faire(Operation::Effacer),
        &|| drop(suivi(afficher(&DEPART))),
        &|| drop(suivi(Operation::Bini)),
        &|| drop(suivi(Operation::Effacer)),
    ];
    for (i, envoyer) in envois.iter().enumerate() {
        let avant = b.horloge.maintenant();
        envoyer();
        // rien n'attend : l'envoi rend la main bien avant le délai
        assert!(b.horloge.maintenant() - avant < Duration::from_secs(5), "envoi {i}");
        assert!(!b.service.etat().occupe);
        b.passer(Duration::from_secs(6));
        assert_eq!(b.relus().len(), i, "envoi {i} : relu trop tôt");
        b.passer(Duration::from_secs(6));
        let attendu: Vec<Option<i32>> = b.dernier_envoi().into_iter().map(Some).collect();
        assert_eq!(b.relus().len(), i + 1, "envoi {i} : pas relu");
        assert_eq!(b.relus().last().unwrap().as_ref(), Some(&attendu), "envoi {i}");
        assert!(!b.service.etat().occupe);
        // une fois, pas toutes les 12 secondes
        b.passer(Duration::from_secs(60));
        assert_eq!(b.relus().len(), i + 1);
    }
    assert_eq!(b.journal().matches("Toutes les palettes sont en place.").count(), 5);
}

/// Deux envois de suite : seul le dernier est relu, après son propre délai.
#[test]
fn un_nouvel_envoi_remplace_la_relecture_prevue() {
    let b = banc();
    b.verifier_apres(false, Some(12));
    b.ouvrir(Cible::Tableau).unwrap();
    b.faire(Operation::Bini);
    b.passer(Duration::from_secs(8));
    b.faire(Operation::Effacer);
    b.passer(Duration::from_secs(8));
    assert_eq!(b.relus().len(), 0);
    b.passer(Duration::from_secs(4));
    let bleu: Vec<Option<i32>> = b.dernier_envoi().into_iter().map(Some).collect();
    assert_eq!(b.relus(), [Some(bleu)]);
}

/// La veille envoie le bleu ou BINI toute seule : elle est relue aussi.
#[test]
fn la_veille_est_relue() {
    let b = banc();
    b.service.parametres(Parametres { envoi_seul: false, duree_min: 1, veille: Veille::Bini, verification: Some(12), ..Parametres::default() });
    b.ouvrir(Cible::Tableau).unwrap();
    b.faire(afficher(&DEPART));
    b.passer(UNE_MINUTE);
    assert_eq!(b.envois().last(), Some(&(GenreEnvoi::Bini, false)));
    b.passer(Duration::from_secs(12));
    let bini: Vec<Option<i32>> = b.dernier_envoi().into_iter().map(Some).collect();
    assert_eq!(b.relus(), [Some(bini)]);
}

/// Jamais de question en « envoi seul », ni « Vérifier après » décoché, ni après
/// une déconnexion ; un envoi à la main garde son propre réglage.
#[test]
fn pas_de_relecture_sans_l_avoir_demandee() {
    for (envoi_seul, verification) in [(true, Some(12)), (false, None)] {
        let b = banc();
        b.verifier_apres(envoi_seul, verification);
        b.ouvrir(Cible::Tableau).unwrap();
        for op in [Operation::Bini, Operation::Effacer] {
            b.faire(op);
            b.passer(UNE_MINUTE);
        }
        assert_eq!((b.relus().len(), envoi_seul && b.questions() > 0), (0, false));
    }
    let b = banc();
    b.verifier_apres(false, Some(12));
    b.ouvrir(Cible::Tableau).unwrap();
    b.faire(afficher(&DEPART));
    b.passer(UNE_MINUTE);
    assert_eq!(b.relus().len(), 0);
    // réglage passé en « envoi seul » pendant l'attente
    b.faire(Operation::Bini);
    b.verifier_apres(true, Some(12));
    b.passer(UNE_MINUTE);
    assert_eq!(b.relus().len(), 0);
    b.verifier_apres(false, Some(12));
    b.faire(Operation::Bini);
    b.faire(Operation::Deconnecter);
    b.ouvrir(Cible::Tableau).unwrap();
    b.passer(UNE_MINUTE);
    assert_eq!(b.relus().len(), 0);
}
