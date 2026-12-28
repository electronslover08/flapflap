//! Modules joints à travers le COTAP-I (mode « Cotapi » de Palinc_Test) :
//! service complet contre le contrôleur et les modules simulés. Le simulateur
//! suit le code de Palinc_Test ; le vrai contrôleur n'a jamais été capturé.

use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use flapflap_core::horloge::{DateHeure, HorlogeVirtuelle};
use flapflap_core::message::Message;
use flapflap_core::palinc::{Action, Assistant, Champs, Maj};
use flapflap_core::port::{Format, InfoPort, Port};
use flapflap_core::service::*;
use flapflap_core::simulateur::bus::{Bus, ModuleSimule};
use flapflap_core::simulateur::cotapi::Cotapi;
use flapflap_core::simulateur::{Appareil, PortSimule, Temoin};
use flapflap_core::Niveau;

#[derive(Default)]
struct Journal(Mutex<Vec<(String, Niveau)>>);

impl Sortie for Journal {
    fn journal(&self, message: &Message, niveau: Niveau) {
        self.0.lock().unwrap().push((message.to_string(), niveau));
    }
    fn etat(&self, _: &EtatService) {}
    fn alertes(&self, _: &[Message]) {}
    fn relu(&self, _: Option<&[Option<i32>]>) {}
    fn progression(&self, _: Option<u8>) {}
}

/// Appareil qui répond toujours la même chose, et garde ce qu'il a reçu.
struct Fixe {
    reponse: Vec<u8>,
    echo: bool,
    recus: Vec<Vec<u8>>,
}

impl Appareil for Fixe {
    fn recevoir(&mut self, octets: &[u8]) -> Vec<u8> {
        self.recus.push(octets.to_vec());
        let mut s = if self.echo { octets.to_vec() } else { Vec::new() };
        s.extend(&self.reponse);
        s
    }
}

/// Adaptateur qui refuse le BREAK (CH340, constaté le 24.12.2026) ; avec
/// `perdu`, il disparaît en plus à ce moment-là.
struct SansBreak {
    port: Box<dyn Port>,
    perdu: bool,
    mort: bool,
}

impl SansBreak {
    fn vivant(&mut self) -> io::Result<&mut dyn Port> {
        if self.mort {
            return Err(io::Error::from(io::ErrorKind::NotConnected));
        }
        Ok(&mut *self.port)
    }
}

impl Port for SansBreak {
    fn nom(&self) -> String {
        self.port.nom()
    }
    fn format(&self) -> Format {
        self.port.format()
    }
    fn ecrire(&mut self, octets: &[u8]) -> io::Result<()> {
        self.vivant()?.ecrire(octets)
    }
    fn lire(&mut self, delai: Duration) -> io::Result<Vec<u8>> {
        self.vivant()?.lire(delai)
    }
    fn vider_entree(&mut self) -> io::Result<()> {
        self.vivant()?.vider_entree()
    }
    fn attendre_emission(&mut self) -> io::Result<()> {
        self.vivant()?.attendre_emission()
    }
    fn rts(&mut self, niveau: bool) -> io::Result<()> {
        self.vivant()?.rts(niveau)
    }
    fn dtr(&mut self, niveau: bool) -> io::Result<()> {
        self.vivant()?.dtr(niveau)
    }
    fn break_ligne(&mut self, _actif: bool) -> io::Result<()> {
        self.mort = self.perdu;
        Err(io::Error::other("erreur 31"))
    }
}

/// Matériel simulé présenté comme RÉEL : les verrous d'écriture s'appliquent.
struct CommeReel {
    simule: FabriqueSimulee,
    /// `Some(perdu)` : adaptateur qui refuse le BREAK.
    sans_break: Option<bool>,
    fixe: Option<Temoin<Fixe>>,
}

impl Fabrique for CommeReel {
    fn lister(&self) -> Result<Vec<InfoPort>, String> {
        self.simule.lister()
    }
    fn ouvrir(&self, nom: &str, format: Format, cible: Cible) -> Result<Box<dyn Port>, String> {
        match &self.fixe {
            Some(f) => Ok(Box::new(PortSimule::avec(nom, f.clone(), format, self.simule.horloge.clone()))),
            None => {
                let port = self.simule.ouvrir(nom, format, cible)?;
                Ok(match self.sans_break {
                    Some(perdu) => Box::new(SansBreak { port, perdu, mort: false }),
                    None => port,
                })
            }
        }
    }
}

struct Banc {
    service: Service,
    journal: Arc<Journal>,
    cotapi: Temoin<Cotapi>,
    bus: Temoin<Bus>,
    dossier: PathBuf,
}

impl Drop for Banc {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dossier);
    }
}

fn banc(nom: &str, fixe: Option<Temoin<Fixe>>) -> Banc {
    banc_avec(nom, fixe, None)
}

fn banc_avec(nom: &str, fixe: Option<Temoin<Fixe>>, sans_break: Option<bool>) -> Banc {
    let horloge = Arc::new(HorlogeVirtuelle::new());
    let bus = Bus::new([
        (0, ModuleSimule::new(14, 0x01, [0x00, 0x3F, 0x27, 0x17])),
        (7, ModuleSimule::new(12, 0x42, [0x00, 0x3F, 0x27, 0x18])),
    ]);
    let simule = FabriqueSimulee { horloge: horloge.clone(), cotapi: Temoin::new(Cotapi::new(20, 1)), bus: Temoin::new(bus) };
    let (cotapi, bus) = (simule.cotapi.clone(), simule.bus.clone());
    let journal = Arc::new(Journal::default());
    let dossier = std::env::temp_dir().join(format!("flapflap-modcot-{nom}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dossier);
    let service = Service::demarrer(Config {
        fabrique: Arc::new(CommeReel { simule, sans_break, fixe }),
        horloge,
        sortie: journal.clone(),
        heure: Arc::new(|| DateHeure { annee: 2026, mois: 12, jour: 24, heure: 18, minute: 5, seconde: 7 }),
        chemin_protocole: dossier.join("Palinc.log"),
    });
    service.parametres(Parametres { envoi_seul: true, maintenir: false, adresse: 20, ..Parametres::default() });
    Banc { service, journal, cotapi, bus, dossier }
}

impl Banc {
    fn connecter(&self, cible: Cible, bauds: u32, format: &str) {
        let p = ParametresConnexion { port: PORT_SIMULE.into(), bauds, format: format.into(), cible, rts_emission: true };
        self.service.executer(Operation::Connecter(p)).unwrap();
    }
    fn par_cotapi(&self) {
        self.connecter(Cible::ModulesCotapi, 9600, "7E1");
    }
    fn palinc(&self, action: Action, champs: &Champs) -> (Assistant, Maj) {
        match self.service.executer(Operation::Palinc { action, champs: Box::new(champs.clone()) }).unwrap() {
            Resultat::Palinc { assistant, maj } => (assistant, *maj),
            r => panic!("{r:?}"),
        }
    }
    fn texte(&self) -> String {
        self.journal.0.lock().unwrap().iter().map(|l| l.0.clone()).collect::<Vec<_>>().join("\n")
    }
    fn trames(&self) -> Vec<Vec<u8>> {
        self.bus.appareil().trames.clone()
    }
}

fn champs(adresse: &str) -> Champs {
    Champs { adresse: adresse.into(), nouvelle_adresse: adresse.into(), nb_positions: "62".into(), grand: true, ..Champs::default() }
}

fn message(a: &Assistant) -> String {
    a.message.as_ref().map(ToString::to_string).unwrap_or_default()
}

#[test]
fn ouverture_sans_break_si_le_controleur_repond() {
    let b = banc("ouverture", None);
    b.par_cotapi();
    assert!(b.texte().contains("Le contrôleur 020 répond (S3@)"), "{}", b.texte());
    // la seule question posée est S3, comme le [?] de la fenêtre 00
    assert_eq!(b.cotapi.appareil().recus, [b"\x01\x12020\x13S3\x04".to_vec()]);
    assert_eq!(b.cotapi.appareil().breaks, 0);
    assert!(!b.texte().contains("BREAK"), "{}", b.texte());
    assert!(b.trames().is_empty(), "aucun module touché à l'ouverture");
    assert_eq!(b.service.etat().cible, Some(Cible::ModulesCotapi));
}

/// Constaté le 24.12.2026 : l'adaptateur CH340 (pilote 3.9.2024.9) refuse le
/// BREAK (erreur 31) mais transmet les données. Il n'en est plus question.
#[test]
fn adaptateur_sans_break_reste_connecte() {
    let b = banc_avec("sans-break", None, Some(false));
    b.par_cotapi();
    assert_eq!(b.service.etat().cible, Some(Cible::ModulesCotapi), "{}", b.texte());
    assert!(!b.texte().contains("BREAK"), "{}", b.texte());
    let (_, maj) = b.palinc(Action::Lire, &champs("7"));
    assert!(maj.info_module.unwrap().to_string().starts_with("Module 007 : type 42"));
}

/// Contrôleur muet : le BREAK reste le recours, puis S3 est reposée.
#[test]
fn controleur_muet_break_puis_nouvelle_question() {
    let b = banc("muet", None);
    b.cotapi.appareil().adresse = 21;
    b.par_cotapi();
    assert_eq!(b.cotapi.appareil().breaks, 1);
    let t = b.texte();
    let place = |x: &str| t.find(x).unwrap_or_else(|| panic!("{x}\n---\n{t}"));
    assert!(place("Le contrôleur 020 ne répond pas") < place("Remise à zéro du contrôleur envoyée"));
    let s3 = b.cotapi.appareil().recus.iter().filter(|r| r.ends_with(b"S3\x04")).count();
    assert!(s3 >= 2, "S3 reposée après le BREAK : {s3}");
    assert!(b.service.etat().connecte);

    let b = banc_avec("muet-sans-break", None, Some(false));
    b.cotapi.appareil().adresse = 21;
    b.par_cotapi();
    assert!(b.texte().contains("BREAK refusé par l'adaptateur"), "{}", b.texte());
    assert!(!b.texte().contains("Remise à zéro du contrôleur envoyée") && b.service.etat().connecte, "{}", b.texte());
}

/// Un adaptateur débranché reste une erreur : rien n'est masqué.
#[test]
fn adaptateur_perdu_pendant_le_break() {
    let b = banc_avec("perdu", None, Some(true));
    b.cotapi.appareil().adresse = 21; // muet : sinon aucun BREAK n'est envoyé
    let p = ParametresConnexion { port: PORT_SIMULE.into(), bauds: 9600, format: "7E1".into(), cible: Cible::ModulesCotapi, rts_emission: true };
    assert!(b.service.executer(Operation::Connecter(p)).is_err());
    let _ = b.service.executer(Operation::Deconnecter); // laisse le fil série finir
    assert!(b.texte().contains("Liaison série perdue"), "{}", b.texte());
    assert!(!b.service.etat().connecte);
}

#[test]
fn lire_un_module_large() {
    let b = banc("lire", None);
    b.par_cotapi();
    let (a, _) = b.palinc(Action::Demarrer, &champs("7"));
    assert_eq!((a.page, message(&a)), (1, String::new()));
    let (a, maj) = b.palinc(Action::Lire, &champs("7"));
    assert_eq!(message(&a), "");
    let info = maj.info_module.unwrap().to_string();
    assert_eq!(
        info,
        "Module 007 : type 42 (62 palettes, plus de 180 mm), position 12, n° de série 4138776 [00 3F 27 18], \
         version 01 07, adresse lue 007, état 00, contrôle 00"
    );
    assert_eq!(maj.nb_positions.as_deref(), Some("62"));
    assert_eq!(maj.serie.as_deref(), Some("4138776"));
    // conservé dans le fichier, en plus du journal
    let fichier = std::fs::read_to_string(b.dossier.join("modules-lus.txt")).unwrap();
    assert!(fichier.contains(&info), "{fichier}");
    let (a, _) = b.palinc(Action::Lire, &champs("3"));
    assert_eq!(message(&a), "Module 003 : aucune réponse.");
}

#[test]
fn recherche_signale_les_absents_attendus() {
    let b = banc("recherche", None);
    b.par_cotapi();
    let r = b.service.executer(Operation::ChercherModules).unwrap();
    let Resultat::Modules { lignes, unique, .. } = r else { panic!("{r:?}") };
    assert_eq!(lignes.iter().map(|l| l.adresse).collect::<Vec<_>>(), [0, 7]);
    assert_eq!(unique, None);
    let t = b.texte();
    for a in 1..=6 {
        assert!(t.contains(&format!("Module {a:03} : aucune réponse.")));
    }
    assert!(!t.contains("Module 008"), "adresse vide non attendue : pas d'alerte");
    assert!(t.contains("Recherche terminée : 2 module(s)."));
}

/// Module déplacé par un mauvais réglage : retrouvé à n'importe quelle adresse,
/// sans parcourir les 256 quand rien ne manque ou quand rien ne répond.
#[test]
fn recherche_un_module_egare() {
    let adresses = |b: &Banc| {
        let Resultat::Modules { lignes, .. } = b.service.executer(Operation::ChercherModules).unwrap() else { panic!() };
        lignes.iter().map(|l| l.adresse).collect::<Vec<_>>()
    };
    let suite = "Recherche aux adresses 016 à 254";

    let b = banc("egare", None);
    b.bus.appareil().modules.remove(&7);
    b.bus.appareil().modules.insert(99, ModuleSimule::new(3, 0x01, [0x00, 0x01, 0xE2, 0x40]));
    b.par_cotapi();
    assert_eq!(adresses(&b), [0, 99]);
    let t = b.texte();
    assert!(t.contains(&format!("1 modules trouvés sur 8. {suite}")), "{t}");
    assert!(t.contains("Module 099 : type 01 (40 palettes), position 3, n° de série 123456"), "{t}");
    // le simulateur passe les lectures 90+n au bus en D0+n
    assert!(b.trames().iter().all(|t| matches!(t[1], 0xD0..=0xDF)), "lectures seulement");

    // les huit sont là, dont un à l'adresse 012 : pas de seconde recherche
    let b = banc("complet", None);
    for a in [1, 2, 3, 4, 5, 6, 12] {
        b.bus.appareil().modules.insert(a, ModuleSimule::new(0, 0x42, [0, 0, 0, a]));
    }
    b.bus.appareil().modules.remove(&7);
    b.par_cotapi();
    assert_eq!(adresses(&b), [0, 1, 2, 3, 4, 5, 6, 12]);
    assert!(!b.texte().contains(suite));

    // aucun module : la liaison est en cause
    let b = banc("aucun", None);
    b.bus.appareil().modules.clear();
    b.par_cotapi();
    assert!(adresses(&b).is_empty());
    assert!(!b.texte().contains(suite));
}

/// Mouvements : ni recherche, ni confirmation, aucun réglage touché. (Le
/// simulateur note les commandes 80+n en C0+n, sauf celles qu'il traite lui-même.)
#[test]
fn mouvements_par_le_controleur() {
    let b = banc("mouvements", None);
    b.par_cotapi();
    let mut c = champs("7");
    c.position_essai = "30".into();
    b.palinc(Action::Aller, &c);
    assert_eq!(b.bus.appareil().modules[&7].position, 30);
    for action in [Action::Pas, Action::Pulse1, Action::Pulse2, Action::Pulse2, Action::Tourner, Action::Zero] {
        let (a, _) = b.palinc(action, &c);
        assert_eq!(message(&a), "", "{action:?}");
    }
    let (a, _) = b.palinc(Action::Lire, &c);
    assert_eq!((a.pulses1, a.pulses2), (1, 2));
    let envoyees: Vec<_> = b.trames().into_iter().filter(|t| t[1] & 0x10 == 0).collect();
    let attendues: [&[u8]; 7] =
        [&[0xFF, 0xC0, 7, 30], &[0xFF, 0xC6, 7], &[0xFF, 0xC7, 7], &[0xFF, 0xC7, 7], &[0xFF, 0xC7, 7], &[0xFF, 0x8A, 7], &[0xFF, 0xC5, 7]];
    assert_eq!(envoyees, attendues);
    assert!(!b.dossier.join("sauvegarde-module-007-2026-12-24-180507.txt").exists());
}

#[test]
fn chaque_panne_a_son_message() {
    // (écho seul : `Liaison` le retire de la réponse à S3, d'où « ne répond pas »)
    for (nom, reponse, echo, attendu, controleur) in [
        ("rien", &b""[..], false, "Module 003 : aucune réponse.", "ne répond pas"),
        ("echo", b"", true, "Module 003 : le PC ne reçoit que son propre message", "ne répond pas"),
        ("accuse", b"\x06", false, "Module 003 : le contrôleur accuse réception", "réponse illisible"),
        ("nak", b"\x15", false, "Module 003 : réponse inattendue : 15", "réponse illisible"),
    ] {
        let fixe = Temoin::new(Fixe { reponse: reponse.to_vec(), echo, recus: Vec::new() });
        let b = banc(nom, Some(fixe.clone()));
        b.par_cotapi();
        assert!(b.texte().contains(controleur), "{nom} : {}", b.texte());
        let (a, _) = b.palinc(Action::Lire, &champs("3"));
        assert!(message(&a).starts_with(attendu), "{nom} : {}", message(&a));
        // octets exacts de la première question au module 003
        let premiere = fixe.appareil().recus.iter().find(|t| t.starts_with(b"\x04\x01")).cloned().unwrap();
        assert_eq!(premiere, b"\x04\x01\x12020\x14F50\x1200\x02??9=03\x0A");
    }
}

/// En direct, sur du matériel réel : lecture et rotation permises, adresse et
/// calibration refusées avant tout envoi.
#[test]
fn ecriture_bloquee_sur_le_vrai_materiel() {
    let b = banc("verrou", None);
    b.bus.appareil().modules.insert(1, ModuleSimule::new(3, 2, [0, 0, 0, 1]));
    b.connecter(Cible::Modules, 19200, "8N2");
    let mut c = champs("1");
    b.palinc(Action::Demarrer, &c);
    c.nouvelle_adresse = "5".into();
    c.confirme = true;
    let (a, _) = b.palinc(Action::Suivant, &c);
    assert!(message(&a).starts_with("Bloqué pour l'instant"));
    assert!(b.trames().is_empty());
    c.nouvelle_adresse = "001".into(); // même adresse, écrite autrement
    let (a, _) = b.palinc(Action::Suivant, &c);
    assert_eq!((a.page, message(&a)), (3, String::new()));
    let avant = b.trames().len();
    let (a, _) = b.palinc(Action::Suivant, &c);
    assert!(message(&a).starts_with("Bloqué pour l'instant"));
    assert!(!a.calib_demarree);
    assert_eq!(b.trames().len(), avant);
    assert!(b.trames().iter().all(|t| !matches!(t[1], 0xCB | 0xCC | 0xCE)));
}

// ------------------------------------------------------------ réparation
const SERIE: [u8; 4] = [0x00, 0x01, 0xE2, 0x40];

/// Tableau de Sierre, types réels supposés ; Destination déréglée : type 01,
/// adresse 012, comme après [Suivant] de Palinc_Test sans correction.
fn sierre(nom: &str) -> Banc {
    let b = banc(nom, None);
    {
        let mut bus = b.bus.appareil();
        bus.modules.clear();
        for (a, t) in [(0, 0x01), (1, 0x02), (2, 0x41), (3, 0x42), (4, 0x42), (5, 0x42), (6, 0x42)] {
            bus.modules.insert(a, ModuleSimule::new(0, t, [0, 0, 1, a]));
        }
        bus.modules.insert(12, ModuleSimule::new(5, 0x01, SERIE));
    }
    b.par_cotapi();
    b
}

fn reparer(b: &Banc, adresse: &str, place: &str, confirme: bool) -> (Assistant, Maj) {
    let c = Champs { place: place.into(), confirme, ..champs(adresse) };
    b.palinc(Action::Reparer, &c)
}

fn chercher(b: &Banc) {
    b.service.executer(Operation::ChercherModules).unwrap();
}

/// Trames d'écriture parties sur le bus (type et adresse).
fn ecritures(b: &Banc) -> Vec<Vec<u8>> {
    b.trames().into_iter().filter(|t| matches!(t[1], 0x81..=0x8F | 0xC1..=0xCF)).collect()
}

#[test]
fn reparer_sauvegarde_demande_puis_ecrit() {
    let b = sierre("reparer");
    chercher(&b);
    let (a, maj) = reparer(&b, "12", "destination", false);
    assert_eq!(message(&a), "");
    assert!(ecritures(&b).is_empty(), "rien n'est écrit avant la confirmation");

    let texte = maj.confirmer.expect("confirmation").message.to_string();
    for attendu in [
        "Destination : trouvé à l'adresse 012, type 01 (40 palettes), n° de série 123456.",
        "Type 42 (62 palettes, plus de 180 mm) : FF 8D 0C 42",
        "04 01 12 30 32 30 14 46 35 30 12 30 30 02 3F 3F 38 3D 30 3C 34 32 0A",
        "Adresse 007 : FF 8E 0C 07",
        "04 01 12 30 32 30 14 46 35 30 12 30 30 02 3F 3F 38 3E 30 3C 30 37 0A",
        "Catégorie, Via 1, Remarque, Via 2.",
        "(40 valeurs de calibration sur 62)",
    ] {
        assert!(texte.contains(attendu), "{attendu}\n---\n{texte}");
    }
    let nom = "sauvegarde-module-012-2026-12-24-180507.txt";
    let fichier = std::fs::read_to_string(b.dossier.join(nom)).unwrap();
    assert!(texte.contains(nom));
    for attendu in ["n° de série 123456 [00 01 E2 40]", "39 =   585", "FF 8D 0C 42", "Module 006 : type 42"] {
        assert!(fichier.contains(attendu), "{attendu}\n---\n{fichier}");
    }

    let (a, maj) = reparer(&b, "12", "destination", true);
    assert_eq!(message(&a), "");
    assert_eq!(ecritures(&b), [vec![0xFF, 0x8D, 12, 0x42], vec![0xFF, 0x8E, 12, 7]]);
    assert_eq!((maj.module_retire, maj.adresse.as_deref()), (Some(12), Some("7")));
    assert!(maj.info_module.unwrap().to_string().starts_with("Réparation relue et juste : Destination, adresse 007"));
    let bus = b.bus.appareil();
    assert_eq!((bus.modules[&7].type_module, bus.modules[&7].serie), (0x42, SERIE));
    assert_eq!(bus.modules.len(), 8);
    assert!(!b.texte().contains("autre module ne répond plus"));
}

/// L'adresse du module déréglé peut être n'importe laquelle, jusqu'à 255.
#[test]
fn reparer_un_module_a_une_adresse_haute() {
    for adresse in [8u8, 15, 16, 100, 200, 254, 255] {
        let b = sierre(&format!("haute-{adresse}"));
        {
            let mut bus = b.bus.appareil();
            let m = bus.modules.remove(&12).unwrap();
            bus.modules.insert(adresse, m);
        }
        let Resultat::Modules { lignes, .. } = b.service.executer(Operation::ChercherModules).unwrap() else { panic!() };
        let trouvees: Vec<u8> = lignes.iter().map(|l| l.adresse).collect();
        assert_eq!(trouvees, [0, 1, 2, 3, 4, 5, 6, adresse]);

        let texte = adresse.to_string();
        let (a, maj) = reparer(&b, &texte, "destination", false);
        assert_eq!(message(&a), "", "{adresse}");
        assert!(maj.confirmer.unwrap().message.to_string().contains(&format!("trouvé à l'adresse {adresse:03}")));
        assert!(ecritures(&b).is_empty(), "{adresse}");
        let (a, _) = reparer(&b, &texte, "destination", true);
        assert_eq!(message(&a), "", "{adresse}");
        assert_eq!(ecritures(&b), [vec![0xFF, 0x8D, adresse, 0x42], vec![0xFF, 0x8E, adresse, 7]]);
        let bus = b.bus.appareil();
        assert_eq!(bus.modules.keys().copied().collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5, 6, 7]);
        assert_eq!((bus.modules[&7].type_module, bus.modules[&7].serie), (0x42, SERIE));
    }
}

/// Carte de remplacement à l'adresse d'un autre module (003) : refus tant que
/// d'autres modules sont branchés, réparation si Destination est seul.
#[test]
fn reparer_une_carte_a_l_adresse_d_un_autre() {
    let b = sierre("double");
    let m = b.bus.appareil().modules.remove(&12).unwrap();
    b.bus.appareil().modules.insert(3, m);
    chercher(&b);
    let (a, _) = reparer(&b, "3", "destination", false);
    assert!(message(&a).contains("Le module 004 a une adresse plus haute que 003"), "{}", message(&a));

    b.bus.appareil().modules.retain(|a, _| *a == 3);
    chercher(&b);
    let (a, maj) = reparer(&b, "3", "destination", false);
    assert_eq!(message(&a), "");
    assert!(maj.confirmer.unwrap().message.to_string().contains("aucun module de même taille n'a été lu"));
    reparer(&b, "3", "destination", true);
    assert_eq!(ecritures(&b), [vec![0xFF, 0x8D, 3, 0x42], vec![0xFF, 0x8E, 3, 7]]);
    assert_eq!(b.bus.appareil().modules.keys().copied().collect::<Vec<_>>(), [7]);
}

/// Une confirmation ne sert qu'une fois, et jamais sans sauvegarde.
/// Vrai tableau, 24.12.2026 : la carte de Destination partage l'adresse 1 avec
/// Minute. Tableau complet, l'écriture est refusée ; carte seule, elle passe.
#[test]
fn reparer_la_carte_seule_a_l_adresse_1() {
    let b = sierre("seule");
    chercher(&b);
    let (a, maj) = reparer(&b, "1", "destination", false);
    assert!(message(&a).contains("adresse plus haute"), "{}", message(&a));
    assert!(maj.confirmer.is_none() && ecritures(&b).is_empty());

    {
        let mut bus = b.bus.appareil();
        let m = bus.modules.remove(&12).unwrap();
        bus.modules.clear();
        bus.modules.insert(1, m);
    }
    let Resultat::Modules { lignes, .. } = b.service.executer(Operation::ChercherModules).unwrap() else { panic!() };
    assert_eq!(lignes.iter().map(|l| l.adresse).collect::<Vec<_>>(), [1]);
    let (a, maj) = reparer(&b, "1", "destination", false);
    assert_eq!(message(&a), "");
    let texte = maj.confirmer.unwrap().message.to_string();
    for attendu in [
        "Destination : trouvé à l'adresse 001, type 01 (40 palettes)",
        "FF 8D 01 42 (message complet : 04 01 12 30 32 30 14 46 35 30 12 30 30 02 3F 3F 38 3D 30 31 34 32 0A)",
        "FF 8E 01 07 (message complet : 04 01 12 30 32 30 14 46 35 30 12 30 30 02 3F 3F 38 3E 30 31 30 37 0A)",
        "aucun module de même taille n'a été lu",
    ] {
        assert!(texte.contains(attendu), "{attendu}\n---\n{texte}");
    }
    let (a, _) = reparer(&b, "1", "destination", true);
    assert_eq!(message(&a), "");
    assert_eq!(ecritures(&b), [vec![0xFF, 0x8D, 1, 0x42], vec![0xFF, 0x8E, 1, 7]]);
    let bus = b.bus.appareil();
    assert_eq!(bus.modules.keys().copied().collect::<Vec<_>>(), [7]);
    assert_eq!((bus.modules[&7].type_module, bus.modules[&7].serie), (0x42, SERIE));
}

#[test]
fn reparer_refuse_une_confirmation_sans_plan() {
    let b = sierre("sans-plan");
    chercher(&b);
    let (a, _) = reparer(&b, "12", "destination", true);
    assert!(message(&a).contains("ne correspond plus à la sauvegarde"));
    // autre place, puis module changé entre la sauvegarde et la confirmation
    reparer(&b, "12", "destination", false);
    let (a, _) = reparer(&b, "12", "via2", true);
    assert!(message(&a).contains("ne correspond plus"));
    reparer(&b, "12", "destination", false);
    b.bus.appareil().modules.get_mut(&12).unwrap().serie = [9, 9, 9, 9];
    let (a, _) = reparer(&b, "12", "destination", true);
    assert!(message(&a).contains("ne correspond plus"));
    assert!(ecritures(&b).is_empty());
}

#[test]
fn reparer_refuse_dans_le_doute() {
    type Prepare = fn(&mut std::collections::BTreeMap<u8, ModuleSimule>);
    let cas: [(&str, Prepare, &str, &str, &str); 6] = [
        ("place", |_| (), "12", "", "Choisis d'abord"),
        ("juste", |m| { m.insert(7, ModuleSimule::new(0, 0x42, SERIE)); }, "7", "destination", "Réglages déjà justes"),
        ("occupee", |m| { m.insert(7, ModuleSimule::new(0, 0x42, [1, 1, 1, 1])); }, "12", "destination", "répond déjà à l'adresse 007"),
        // sept modules connus : la recherche va jusqu'au bout et trouve le 040
        ("haute", |m| { m.remove(&3); m.insert(40, ModuleSimule::new(0, 0x42, [1, 1, 1, 1])); }, "12", "destination", "Le module 040 a une adresse plus haute que 012"),
        ("table", |m| for a in 3..=6 { m.get_mut(&a).unwrap().type_module = 0x02 }, "12", "destination", "la table du tableau est à vérifier"),
        ("muet", |_| (), "9", "destination", "Module 009 : aucune réponse."),
    ];
    for (nom, prepare, adresse, place, attendu) in cas {
        let b = sierre(&format!("doute-{nom}"));
        prepare(&mut b.bus.appareil().modules);
        let (a, _) = reparer(&b, adresse, place, false);
        assert!(message(&a).contains("recherche complète"), "{nom} : sans recherche, refus");
        chercher(&b);
        let (a, maj) = reparer(&b, adresse, place, false);
        assert!(message(&a).contains(attendu), "{nom} : {}", message(&a));
        assert!(maj.confirmer.is_none(), "{nom}");
        reparer(&b, adresse, place, true);
        assert!(ecritures(&b).is_empty(), "{nom}");
    }
}

/// Type seul faux : une seule écriture. Module sourd : arrêt après la première.
#[test]
fn reparer_s_arrete_au_premier_ecart() {
    let b = sierre("type-seul");
    let m = b.bus.appareil().modules.remove(&12).unwrap();
    b.bus.appareil().modules.insert(7, m);
    chercher(&b);
    reparer(&b, "7", "destination", false);
    reparer(&b, "7", "destination", true);
    assert_eq!(ecritures(&b), [vec![0xFF, 0x8D, 7, 0x42]]);
    assert_eq!(b.bus.appareil().modules[&7].type_module, 0x42);

    let b = sierre("sourd");
    b.bus.appareil().modules.get_mut(&12).unwrap().ecriture_refusee = true;
    chercher(&b);
    reparer(&b, "12", "destination", false);
    let (a, maj) = reparer(&b, "12", "destination", true);
    assert!(message(&a).contains("répond type 01 (40 palettes) au lieu de 42"), "{}", message(&a));
    assert_eq!(ecritures(&b).len(), 1, "ni répétition, ni adresse");
    assert!(maj.info_module.is_none());
    // il faut une nouvelle recherche avant de recommencer
    let (a, _) = reparer(&b, "12", "destination", false);
    assert!(message(&a).contains("recherche complète"));
}

// ------------------------------------------------------------ fenêtres 01 à 05
fn suivant(b: &Banc, c: &Champs, confirme: bool) -> (Assistant, Maj) {
    b.palinc(Action::Suivant, &Champs { confirme, ..c.clone() })
}

fn confirmation(maj: &Maj) -> String {
    maj.confirmer.as_ref().expect("confirmation").message.to_string()
}

/// Destination à sa place (007), bon type : prête pour la calibration.
fn en_place(nom: &str) -> Banc {
    let b = sierre(nom);
    {
        let mut bus = b.bus.appareil();
        let mut m = bus.modules.remove(&12).unwrap();
        m.type_module = 0x42;
        bus.modules.insert(7, m);
    }
    chercher(&b);
    b.palinc(Action::Demarrer, &champs("7"));
    b
}

/// Jusqu'à la fenêtre 03, sans rien écrire : les cases sont celles du module.
fn fenetre_03(b: &Banc) -> Champs {
    let c = Champs { serie: "123456".into(), ..champs("7") };
    let (a, maj) = suivant(b, &c, false);
    assert!(message(&a).contains("vérifie les cases 3 à 6"), "{}", message(&a));
    assert_eq!((a.page, maj.serie.as_deref(), maj.grand), (1, Some("123456"), Some(true)));
    let (a, maj) = suivant(b, &c, false);
    assert_eq!((a.page, message(&a)), (3, String::new()));
    assert!(maj.confirmer.is_none());
    c
}

/// Le 24.12.2026, Via 2 et Destination ont chacun l'adresse de l'autre. Ils
/// sont remis en ordre un par un, seuls sur le bus ; le premier se calibre
/// dans la foulée, sans nouvelle recherche.
#[test]
fn echanger_deux_adresses_un_module_a_la_fois() {
    let b = sierre("echange");
    let seul = |adresse: u8, serie: [u8; 4]| {
        let mut bus = b.bus.appareil();
        bus.modules.clear();
        bus.modules.insert(adresse, ModuleSimule::new(13, 0x42, serie));
    };
    seul(7, [0, 0, 0x8A, 0x63]);
    b.service.executer(Operation::ChercherModules).unwrap();
    let (a, maj) = reparer(&b, "7", "via2", false);
    assert_eq!(message(&a), "");
    assert!(confirmation(&maj).contains("FF 8E 07 06 (message complet : 04 01 12 30 32 30 14 46 35 30 12 30 30 02 3F 3F 38 3E 30 37 30 36 0A)"));
    let (a, _) = reparer(&b, "7", "via2", true);
    assert_eq!(message(&a), "");
    assert_eq!(ecritures(&b), [vec![0xFF, 0x8E, 7, 6]], "le type est déjà juste");

    let c = Champs { serie: "35427".into(), ..champs("6") };
    b.palinc(Action::Demarrer, &c);
    let mut page = 1;
    for clic in 1..=2 {
        let (a, maj) = suivant(&b, &c, false);
        println!("clic {clic} : page {}, {}", a.page, message(&a));
        assert!(maj.confirmer.is_none(), "clic {clic}");
        page = a.page;
        if page == 3 {
            break;
        }
    }
    assert_eq!(page, 3);
    let (_, maj) = suivant(&b, &c, false);
    assert!(confirmation(&maj).contains("Palette visible = n° 0 : FF 8B 06 00"));

    let avant = ecritures(&b).len();
    seul(6, [0, 0, 0x50, 0x7C]);
    b.service.executer(Operation::ChercherModules).unwrap();
    let (a, maj) = reparer(&b, "6", "destination", false);
    assert_eq!(message(&a), "");
    assert!(confirmation(&maj).contains("FF 8E 06 07 (message complet : 04 01 12 30 32 30 14 46 35 30 12 30 30 02 3F 3F 38 3E 30 36 30 37 0A)"));
    let (a, _) = reparer(&b, "6", "destination", true);
    assert_eq!(message(&a), "");
    assert_eq!(ecritures(&b)[avant..], [vec![0xFF, 0x8E, 6, 7]]);
}

#[test]
fn suivant_01_n_ecrit_que_les_differences() {
    let b = en_place("identique");
    fenetre_03(&b);
    assert_eq!(ecritures(&b), [vec![0xFF, 0x8A, 7]], "seulement [Tourner]");

    let b = sierre("differences");
    chercher(&b);
    b.palinc(Action::Demarrer, &champs("12"));
    b.palinc(Action::Lire, &champs("12"));
    let c = Champs { nouvelle_adresse: "7".into(), serie: "4138776".into(), ..champs("12") };
    let (a, maj) = suivant(&b, &c, false);
    assert_eq!((a.page, message(&a)), (1, String::new()));
    let texte = confirmation(&maj);
    for attendu in ["Module 012, type 01 (40 palettes), n° de série 123456.", "FF 8D 0C 42", "N° de série 4138776 : FF 8F 0C 00 3F 27 18", "FF 8E 0C 07"] {
        assert!(texte.contains(attendu), "{attendu}\n---\n{texte}");
    }
    assert!(ecritures(&b).is_empty(), "rien avant la confirmation");
    let (a, maj) = suivant(&b, &c, true);
    assert_eq!((a.page, message(&a)), (3, String::new()));
    assert_eq!((maj.adresse.as_deref(), maj.module_retire), (Some("7"), Some(12)));
    let attendues: [&[u8]; 4] = [&[0xFF, 0x8D, 12, 0x42], &[0xFF, 0x8F, 12, 0x00, 0x3F, 0x27, 0x18], &[0xFF, 0x8E, 12, 7], &[0xFF, 0x8A, 7]];
    assert_eq!(ecritures(&b), attendues);
    assert_eq!(b.bus.appareil().modules[&7].serie, [0x00, 0x3F, 0x27, 0x18]);
    // tout a été relu : la calibration peut suivre sans nouvelle recherche
    let (a, maj) = suivant(&b, &champs("7"), false);
    assert_eq!(message(&a), "");
    assert!(confirmation(&maj).contains("FF 8B 07 00"));
}

#[test]
fn suivant_01_refuse_dans_le_doute() {
    let base = || Champs { serie: "123456".into(), ..champs("12") };
    let cas: [(&str, Champs, &str); 6] = [
        ("lampes", Champs { nb_positions: "2".into(), ..base() }, "40, 62 ou 80"),
        ("serie", Champs { serie: "4000000000".into(), ..base() }, "Numéro de série"),
        ("neuve", Champs { nouvelle_adresse: "255".into(), ..base() }, "0 à 254"),
        ("occupee", Champs { nouvelle_adresse: "6".into(), ..base() }, "répond déjà à l'adresse 006"),
        ("sans-recherche", base(), "recherche complète"),
        ("haute", Champs { adresse: "3".into(), nouvelle_adresse: "3".into(), nb_positions: "40".into(), serie: String::new(), ..base() }, "adresse plus haute que 003"),
    ];
    for (nom, c, attendu) in cas {
        let b = sierre(&format!("01-{nom}"));
        if nom != "sans-recherche" {
            chercher(&b);
        }
        b.palinc(Action::Demarrer, &c);
        b.palinc(Action::Lire, &c);
        let (a, maj) = suivant(&b, &c, false);
        assert!(message(&a).contains(attendu), "{nom} : {}", message(&a));
        assert!(maj.confirmer.is_none() && a.page == 1, "{nom}");
        suivant(&b, &c, true);
        assert!(ecritures(&b).is_empty(), "{nom}");
    }
}

/// Fenêtres 03 à 05 : trames de Palinc_Test, deux confirmations, une sauvegarde.
#[test]
fn calibration_guidee_complete() {
    let b = en_place("guidee");
    let mut c = fenetre_03(&b);
    let avant = b.trames().len();
    let (a, maj) = suivant(&b, &c, false);
    assert!(!a.calib_demarree);
    let texte = confirmation(&maj);
    assert!(texte.contains("Palette visible = n° 0 : FF 8B 07 00") && texte.contains("(62 valeurs de calibration sur 62)"), "{texte}");
    let mouvements = |depuis: usize| -> Vec<Vec<u8>> {
        b.trames()[depuis..].iter().filter(|t| t[1] & 0x10 == 0).cloned().collect()
    };
    assert!(mouvements(avant).is_empty());
    let (a, _) = suivant(&b, &c, true);
    assert!(a.calib_demarree && a.page == 3, "{}", message(&a));
    assert_eq!(mouvements(avant), [vec![0xFF, 0x8B, 7, 0], vec![0xFF, 0xC6, 7], vec![0xFF, 0xC6, 7], vec![0xFF, 0xC6, 7]]);

    let (a, _) = suivant(&b, &c, false);
    assert_eq!(a.page, 4);
    b.palinc(Action::Pulse1, &c);
    let avant = b.trames().len();
    c.position_calib = "62".into();
    let (a, _) = suivant(&b, &c, false);
    assert!(message(&a).contains("hors plage 0-61"), "{}", message(&a));
    c.position_calib = "17".into();
    let (_, maj) = suivant(&b, &c, false);
    assert!(confirmation(&maj).contains("FF 8B 07 11"));
    assert!(mouvements(avant).is_empty());
    let (a, _) = suivant(&b, &c, true);
    assert!(a.calib_validee, "{}", message(&a));
    assert_eq!(mouvements(avant), [vec![0xFF, 0x8B, 7, 17]]);
    for _ in 0..9 {
        b.palinc(Action::Pulse2, &c);
    }
    let (a, maj) = b.palinc(Action::Redemarrer, &c);
    assert_eq!((a.page, maj.remarque.as_deref()), (5, Some("OK")));
    assert_eq!(maj.protocole.unwrap().pulses, "9");
}

#[test]
fn calibration_refusee_dans_le_doute() {
    // confirmation sans demande, ou module changé entre-temps
    let b = en_place("calib-doute");
    let c = fenetre_03(&b);
    let (a, _) = suivant(&b, &c, true);
    assert!(message(&a).contains("ne correspond plus à la sauvegarde"));
    suivant(&b, &c, false);
    b.bus.appareil().modules.get_mut(&7).unwrap().serie = [9, 9, 9, 9];
    let (a, _) = suivant(&b, &c, true);
    assert!(message(&a).contains("ne correspond plus"));
    // une autre action entre la demande et la réponse annule la demande
    suivant(&b, &c, false);
    b.palinc(Action::Pas, &c);
    let (a, _) = suivant(&b, &c, true);
    assert!(message(&a).contains("ne correspond plus"));
    assert!(!ecritures(&b).iter().any(|t| t[1] == 0x8B));

    // fenêtre 04 : l'adresse a changé dans la colonne de droite
    suivant(&b, &c, false);
    suivant(&b, &c, true);
    suivant(&b, &c, false);
    let (a, _) = suivant(&b, &Champs { position_calib: "3".into(), ..champs("6") }, false);
    assert!(message(&a).contains("pas été commencée sur le module 006"), "{}", message(&a));
    assert!(!ecritures(&b).iter().any(|t| t[2] == 6));
}

// ------------------------------------------------------------ autres fonctions
#[test]
fn sauvegarder_puis_restaurer() {
    let b = en_place("restaurer");
    let c = champs("7");
    let (a, _) = b.palinc(Action::Restaurer, &c);
    assert!(message(&a).contains("Aucune sauvegarde entière"), "{}", message(&a));
    let (a, maj) = b.palinc(Action::Sauvegarder, &c);
    assert_eq!(message(&a), "");
    assert!(maj.info_module.unwrap().to_string().contains("(62 valeurs de calibration sur 62)"));
    // la même table ne se restaure pas ; une table abîmée, oui
    let (a, _) = b.palinc(Action::Restaurer, &c);
    assert!(message(&a).contains("Aucune sauvegarde entière"));
    b.bus.appareil().modules.get_mut(&7).unwrap().calibration.insert(5, 999);
    let (a, maj) = b.palinc(Action::Restaurer, &c);
    assert_eq!(message(&a), "");
    let texte = confirmation(&maj);
    for attendu in ["Table reprise de sauvegarde-module-007-2026-12-24-180507.txt", "FF 8B 07 5A", "62 éléments de calibration, de FF 8C 07 00 00 00 à FF 8C 07 3D 03 93"] {
        assert!(texte.contains(attendu), "{attendu}\n---\n{texte}");
    }
    // la copie de l'état abîmé est un second fichier
    assert!(b.dossier.join("sauvegarde-module-007-2026-12-24-180507-2.txt").exists());
    assert!(ecritures(&b).is_empty());
    let (a, maj) = b.palinc(Action::Restaurer, &Champs { confirme: true, ..c });
    assert_eq!(message(&a), "");
    assert!(maj.info_module.unwrap().to_string().contains("62 éléments écrits et relus justes"));
    let e = ecritures(&b);
    assert_eq!((e.len(), &e[0][..], &e[6][..]), (63, &[0xFF, 0x8B, 7, 0x5A][..], &[0xFF, 0x8C, 7, 5, 0, 75][..]));
    assert_eq!(b.bus.appareil().modules[&7].calibration[&5], 75);
}

#[test]
fn table_calculee_et_arret_au_premier_ecart() {
    let b = en_place("calculee");
    let c = Champs { palette_visible: "1".into(), ..champs("7") };
    let (_, maj) = b.palinc(Action::TableCalculee, &c);
    assert!(confirmation(&maj).contains("palette 1 visible, position 5 impulsions"), "{}", confirmation(&maj));
    // le module bouge avant la confirmation : la table ne vaut plus
    b.bus.appareil().modules.get_mut(&7).unwrap().position = 6;
    let (a, _) = b.palinc(Action::TableCalculee, &Champs { confirme: true, ..c.clone() });
    assert!(message(&a).contains("ne correspond plus"));
    assert!(ecritures(&b).is_empty());
    b.palinc(Action::TableCalculee, &c);
    let (a, _) = b.palinc(Action::TableCalculee, &Champs { confirme: true, ..c.clone() });
    assert_eq!(message(&a), "");
    // 6 + 9 = 15, puis 15 − 15,48 = −0,48 : 0, donc 960
    let bus = b.bus.appareil();
    assert_eq!([0, 1, 2].map(|n| bus.modules[&7].calibration[&n]), [15, 960, 944]);
    drop(bus);

    let b = en_place("table-sourde");
    b.palinc(Action::TableCalculee, &c);
    b.bus.appareil().modules.get_mut(&7).unwrap().ecriture_refusee = true;
    let (a, _) = b.palinc(Action::TableCalculee, &Champs { confirme: true, ..c });
    assert!(message(&a).contains("Élément 0 : relu 0 au lieu de 14"), "{}", message(&a));
    assert_eq!(ecritures(&b).len(), 2, "le préalable et un seul élément");
}

#[test]
fn tester_toutes_les_positions() {
    let b = en_place("tester");
    let (a, maj) = b.palinc(Action::Tester, &Champs { place: "destination".into(), ..champs("7") });
    assert_eq!(message(&a), "");
    assert_eq!(maj.info_module.unwrap().to_string(), "Module 007 : 62 positions testées sur 62, 0 écart(s).");
    assert!(b.texte().contains("Position 61 relue juste."));
    assert_eq!(b.bus.appareil().modules[&7].position, 5, "revenu à sa position de départ");
    assert!(ecritures(&b).iter().all(|t| t[1] == 0xC0));

    // palette bloquée en 5 : arrêt après trois écarts de suite
    let b = en_place("tester-bloque");
    b.bus.appareil().modules.get_mut(&7).unwrap().bloque = true;
    let (_, maj) = b.palinc(Action::Tester, &champs("7"));
    assert_eq!(maj.info_module.unwrap().to_string(), "Module 007 : 3 positions testées sur 62, 3 écart(s).");
    assert!(b.texte().contains("Position 2 demandée, position 5 relue."));

    let b = en_place("tester-type");
    b.bus.appareil().modules.get_mut(&7).unwrap().type_module = 0x80;
    let (a, _) = b.palinc(Action::Tester, &champs("7"));
    assert!(message(&a).contains("nombre de palettes inconnu"), "{}", message(&a));
}

#[test]
fn lecture_a_l_unite() {
    let b = en_place("unite");
    let lire = |commande: &str, element: &str| {
        let (a, maj) = b.palinc(Action::LireBrut, &Champs { commande: commande.into(), element: element.into(), ..champs("7") });
        (message(&a), maj.info_module.map(|m| m.to_string()).unwrap_or_default())
    };
    assert_eq!(lire("9F", "").1, "FF 9F 07 : réponse 00 01 E2 40 (en décimal : 123456)");
    assert_eq!(lire("9C", "10").1, "FF 9C 07 0A : réponse 0A 00 96 (en décimal : 655510)");
    assert!(lire("9C", "80").0.contains("hors plage 0-79"));
    let avant = b.trames().len();
    // effet inconnu, ou écriture : jamais envoyé
    for c in ["81", "84", "88", "89", "8E", "zz", ""] {
        assert!(lire(c, "0").0.contains("Lecture inconnue"), "{c}");
    }
    assert_eq!(b.trames().len(), avant);
}

/// Cavalier posé : le module, seul, répond à 000 ; la fenêtre 02 le relit à sa
/// vraie adresse une fois le cavalier retiré.
#[test]
fn cavalier_de_test() {
    let b = sierre("cavalier");
    let c = Champs { cavalier: true, nouvelle_adresse: "7".into(), serie: "123456".into(), ..champs("0") };
    let mut m = b.bus.appareil().modules.remove(&12).unwrap();
    m.cavalier = Some(12);
    b.bus.appareil().modules.insert(0, m);
    chercher(&b);
    b.palinc(Action::Demarrer, &c);
    let (_, maj) = b.palinc(Action::Lire, &c);
    assert_eq!(maj.nouvelle_adresse.as_deref(), Some("12"));
    let (a, _) = suivant(&b, &c, false);
    assert!(message(&a).contains("adresse plus haute que 000"), "les autres sont encore branchés");
    b.bus.appareil().modules.retain(|a, _| *a == 0);
    chercher(&b);
    suivant(&b, &c, false);
    let (a, _) = suivant(&b, &c, true);
    assert_eq!((a.page, message(&a)), (2, String::new()));
    assert_eq!(ecritures(&b), [vec![0xFF, 0x8D, 0, 0x42], vec![0xFF, 0x8E, 0, 7]]);
    let (a, _) = suivant(&b, &c, false);
    assert!(message(&a).contains("Module 007 : aucune réponse"), "cavalier encore posé");
    let mut m = b.bus.appareil().modules.remove(&0).unwrap();
    m.cavalier = None;
    b.bus.appareil().modules.insert(7, m);
    let (a, maj) = suivant(&b, &c, false);
    assert_eq!((a.page, message(&a)), (3, String::new()));
    assert_eq!((maj.adresse.as_deref(), maj.cavalier), (Some("7"), Some(false)));
}
