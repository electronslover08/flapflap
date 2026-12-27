//! Le fil série avec un tableau choisi : BINI et sa tenue, envois du suivi,
//! changement de tableau, tableaux inventés de 6 et 7 modules de bout en bout,
//! et aucun octet d'écriture dans un module hors Sierre.

mod fictif;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use fictif::{hautepierre, lire, valbourg};
use flapflap_core::bus_modules::BusModules;
use flapflap_core::cotapi::{hexa, lisible, ADRESSE_DEFAUT};
use flapflap_core::horloge::{DateHeure, Horloge, HorlogeVirtuelle};
use flapflap_core::liaison::Liaison;
use flapflap_core::message::Message;
use flapflap_core::modules_cotapi::{decoder, Ecriture, ModulesCotapi, LIRE_POSITION, PALETTE_VISIBLE};
use flapflap_core::msg;
use flapflap_core::palinc::{Action, Assistant, Champs, Maj};
use flapflap_core::panneau::Panneau;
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
        self.service.parametres(Parametres { envoi_seul, maintenir, adresse: ADRESSE_DEFAUT });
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
        // recoché : le maintien ordinaire reprend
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
    b.faire(Operation::Bini);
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
