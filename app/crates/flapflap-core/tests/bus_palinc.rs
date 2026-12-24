//! Bus des modules et assistant Palinc contre le bus simulé. Reprend TestBus
//! et TestTrames (test_fia_modules.py), TestModules (test_fia_gui.py), et
//! compare trames, écho, formats et Palinc.log aux résultats Python.

mod commun;

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use commun::{cas, liste, octets, texte};
use flapflap_core::bus_modules::*;
use flapflap_core::horloge::{DateHeure, HorlogeVirtuelle};
use flapflap_core::palinc::*;
use flapflap_core::port::Format;
use flapflap_core::simulateur::bus::{Bus, ModuleSimule};
use flapflap_core::simulateur::{PortSimule, Temoin};
use flapflap_core::tables::tables;
use flapflap_core::message::Message;
use flapflap_core::{Journal, Niveau};

// ------------------------------------------------------------- valeurs Python
#[test]
fn trames_echo_et_formats_comme_python() {
    let b = &cas()["bus"];
    for c in b["trames"].as_array().unwrap() {
        let v = c["valeur"].as_u64().map(|v| v as u8);
        let t = trame(c["commande"].as_u64().unwrap() as u8, c["adresse"].as_u64().unwrap() as u8, v);
        assert_eq!(t, octets(&texte(&c["trame"])));
    }
    for c in b["retirer_echo"].as_array().unwrap() {
        let recu = octets(&texte(&c["recu"]));
        let envoye = octets(&texte(&c["envoye"]));
        assert_eq!(retirer_echo(&recu, &envoye), octets(&texte(&c["resultat"])), "{c}");
    }
    for c in b["types"].as_array().unwrap() {
        assert_eq!(decrire_type(c["type"].as_u64().map(|t| t as u8)).to_string(), texte(&c["texte"]));
    }
    for c in b["series"].as_array().unwrap() {
        let s = c["serie"].as_str().map(octets);
        assert_eq!(format_serie(s.as_deref()), texte(&c["format"]));
        assert_eq!(serie_decimale(s.as_deref()), texte(&c["decimale"]));
    }
    for c in b["versions"].as_array().unwrap() {
        let v = c["version"].as_str().map(octets);
        assert_eq!(format_version(v.as_deref()), texte(&c["format"]));
    }
}

#[test]
fn exemples_de_la_doc() {
    assert_eq!(trame(ALLER, 29, Some(20)), b"\xff\xc0\x1d\x14");
    assert_eq!(trame(LIRE_POSITION, 29, None), b"\xff\xd0\x1d");
    assert_eq!(trame(CHANGER_ADRESSE, 29, Some(30)), b"\xff\xce\x1d\x1e");
    let t = b"\xff\xd0\x03";
    assert_eq!(retirer_echo(b"\xff\xd0\x03\x05", t), b"\x05");
    assert_eq!(retirer_echo(b"\x00\xff\xd0\x03\x00", t), b"\x00"); // position 0
    assert_eq!(retirer_echo(b"\x00", t), b"\x00"); // pas d'écho
    assert_eq!(retirer_echo(b"\xff\xd0", t), b""); // écho partiel
}

const QUAND: DateHeure = DateHeure { annee: 2026, mois: 10, jour: 26, heure: 9, minute: 5, seconde: 7 };

fn valeurs(v: &serde_json::Value) -> ValeursProtocole {
    serde_json::from_value(v.clone()).unwrap()
}

#[test]
fn lignes_de_palinc_log_comme_python() {
    for c in liste("protocole") {
        assert_eq!(ligne_protocole(&valeurs(&c["valeurs"]), &texte(&c["remarque"]), &QUAND), texte(&c["ligne"]));
    }
}

// ------------------------------------------------------------- bus simulé
struct BancBus {
    bus: BusModules,
    sim: Temoin<Bus>,
    journal: Arc<Mutex<Vec<String>>>,
}

fn modules_de_test() -> Vec<(u8, ModuleSimule)> {
    vec![
        (0, ModuleSimule::new(14, 1, [0x01, 0x88, 0x3f, 0x00])),
        (1, ModuleSimule::new(1, 2, [0x02, 0, 0, 0])),
        (255, ModuleSimule::new(0, 2, [0x09, 0, 0, 0])),
    ]
}

fn banc_bus(echo: bool) -> BancBus {
    let horloge = Arc::new(HorlogeVirtuelle::new());
    let mut b = Bus::new(modules_de_test());
    b.echo = echo;
    let port = PortSimule::new("COM6", b, Format::lire(19200, "8N2", "").unwrap(), horloge.clone());
    let sim = port.temoin();
    let lignes = Arc::new(Mutex::new(Vec::new()));
    let copie = lignes.clone();
    let journal: Journal = Arc::new(move |m: Message| copie.lock().unwrap().push(m.to_string()));
    let bus = BusModules::new(Box::new(port), horloge, Arc::new(AtomicBool::new(true)), journal, false).unwrap();
    BancBus { bus, sim, journal: lignes }
}

fn verifier_bus(bus: &mut BusModules, sim: &Temoin<Bus>) {
    assert_eq!(bus.position(0).unwrap(), Some(14));
    assert_eq!(bus.type_module(1).unwrap(), Some(2));
    assert_eq!(bus.serie(0).unwrap(), Some(vec![0x01, 0x88, 0x3f, 0x00]));
    assert_eq!(bus.version(1).unwrap(), Some(vec![0x01, 0x07]));
    assert_eq!(bus.position(7).unwrap(), None); // absent
    bus.aller(1, 30).unwrap();
    assert_eq!(bus.position(1).unwrap(), Some(30));
    bus.pas(1).unwrap();
    assert_eq!(bus.position(1).unwrap(), Some(31));
    bus.zero(1).unwrap();
    assert_eq!(bus.position(1).unwrap(), Some(0));
    bus.changer_adresse(255, 9).unwrap();
    assert_eq!(bus.position(255).unwrap(), None);
    assert_eq!(bus.type_module(9).unwrap(), Some(2));
    bus.calibration_debut(9).unwrap();
    bus.calibration_valider(9, 5).unwrap();
    assert_eq!(bus.position(9).unwrap(), Some(5));
    bus.impulsion(9).unwrap();
    assert_eq!(sim.appareil().modules[&9].impulsions, 1);
}

#[test]
fn bus_sans_echo() {
    let mut b = banc_bus(false);
    verifier_bus(&mut b.bus, &b.sim);
}

#[test]
fn bus_avec_echo_et_octet_nul() {
    let mut b = banc_bus(true);
    verifier_bus(&mut b.bus, &b.sim);
}

#[test]
fn chaque_trame_commence_par_un_break() {
    let mut b = banc_bus(false);
    b.bus.position(0).unwrap();
    use flapflap_core::simulateur::Evenement;
    let ev: Vec<Evenement> = b.sim.evenements().into_iter().map(|e| e.1).collect();
    let i = ev.iter().position(|e| *e == Evenement::Ecriture(vec![0xFF, 0xD0, 0x00])).unwrap();
    assert_eq!(ev[i - 2..i], [Evenement::Break(true), Evenement::Break(false)]);
    let j = b.journal.lock().unwrap();
    assert!(j.contains(&"  -> BREAK FF D0 00".to_owned()));
    assert!(j.contains(&"  <- 0E".to_owned()));
}

#[test]
fn recherche_des_modules() {
    let mut b = banc_bus(true);
    let mut vues = Vec::new();
    let trouves = b.bus.chercher(0, 3, &|| false, &mut |a| vues.push(a)).unwrap();
    assert_eq!(trouves, [(0, 14, Some(1)), (1, 1, Some(2))]);
    assert_eq!(vues, [0, 1, 2, 3]);
    // arrêt demandé : aucune adresse interrogée
    assert!(b.bus.chercher(0, 255, &|| true, &mut |_| {}).unwrap().is_empty());
    let tous = b.bus.chercher(0, 255, &|| false, &mut |_| {}).unwrap();
    assert_eq!(tous.iter().map(|t| t.0).collect::<Vec<_>>(), [0, 1, 255]);
}

// ------------------------------------------------------------- assistant
struct BancAssistant {
    banc: BancBus,
    assistant: Assistant,
    champs: Champs,
    lignes: Mutex<Vec<(String, Niveau)>>,
    protocole: PathBuf,
    _dossier: TempDir,
}

/// Dossier temporaire supprimé à la fin du test.
struct TempDir(PathBuf);

impl TempDir {
    fn new(nom: &str) -> Self {
        let d = std::env::temp_dir().join(format!("flapflap-test-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        TempDir(d)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl BancAssistant {
    fn new(nom: &str, echo: bool) -> Self {
        let dossier = TempDir::new(nom);
        let protocole = dossier.0.join("sous-dossier").join("Palinc.log");
        let champs = Champs {
            adresse: "0".into(),
            nouvelle_adresse: "0".into(),
            nb_positions: "62".into(),
            grand: true,
            i_repos: tables().palinc.courant_repos.clone(),
            i_rot: courant_rotation(true).into(),
            position_calib: "0".into(),
            position_essai: "0".into(),
            ..Champs::default()
        };
        BancAssistant {
            banc: banc_bus(echo),
            assistant: Assistant::default(),
            champs,
            lignes: Mutex::new(Vec::new()),
            protocole,
            _dossier: dossier,
        }
    }

    fn action(&mut self, action: Action) -> Maj {
        self.action_sur(action, true)
    }

    fn action_sur(&mut self, action: Action, connecte: bool) -> Maj {
        let lignes = &self.lignes;
        let consigner = |m: Message, n: Niveau| lignes.lock().unwrap().push((m.to_string(), n));
        let ctx = Contexte { consigner: &consigner, chemin_protocole: &self.protocole, quand: QUAND };
        let bus = connecte.then_some(&mut self.banc.bus);
        self.assistant.executer(action, &self.champs, bus, &ctx).unwrap()
    }

    fn journal(&self) -> String {
        self.lignes.lock().unwrap().iter().map(|l| l.0.clone()).collect::<Vec<_>>().join("\n")
    }

    fn position(&self, adresse: u8) -> u8 {
        self.banc.sim.appareil().modules[&adresse].position
    }

    /// Champs mis à jour par l'interface (adresse suivie par la case 6...).
    fn appliquer(&mut self, maj: &Maj) {
        if let Some(a) = &maj.adresse {
            self.champs.adresse = a.clone();
            self.champs.nouvelle_adresse = a.clone();
        }
        if let Some(v) = &maj.nouvelle_adresse {
            self.champs.nouvelle_adresse = v.clone();
        }
        if let Some(v) = &maj.nb_positions {
            self.champs.nb_positions = v.clone();
        }
        if let Some(v) = &maj.serie {
            self.champs.serie = v.clone();
        }
        if let Some(v) = &maj.protocole {
            self.champs.protocole = v.clone();
        }
        if let Some(v) = &maj.remarque {
            self.champs.remarque = v.clone();
        }
    }
}

#[test]
fn sans_connexion() {
    let mut b = BancAssistant::new("sans-connexion", false);
    b.assistant.page = 1;
    b.action_sur(Action::Suivant, false);
    assert_eq!(b.assistant.page, 1);
    assert!(texte_assistant(&b.assistant).contains("Pas connecté"));
}

#[test]
fn chercher_lire_aller_pas() {
    let mut b = BancAssistant::new("lire", true);
    b.champs.adresse = "1".into();
    b.champs.position_essai = "30".into();
    b.action(Action::Aller);
    assert_eq!(b.position(1), 30);
    let maj = b.action(Action::Lire);
    assert!(maj.info_module.unwrap().to_string().contains("position 30"));
    assert_eq!(maj.nb_positions.as_deref(), Some("62"));
    assert_eq!(maj.nouvelle_adresse.as_deref(), Some("1"));
    assert_eq!(maj.position_essai.as_deref(), Some("30"));
    let m = maj.module.expect("ligne du module");
    assert_eq!((m.adresse, m.type_texte.to_string(), m.position.as_str()), (1, "2 (62 palettes)".into(), "30"));
    b.action(Action::Pas);
    assert_eq!(b.position(1), 31);
    assert!(b.journal().contains("Module 001 : pas."));
    b.champs.position_essai = "80".into();
    b.action(Action::Aller);
    assert!(b.journal().contains("position 80 hors plage 0-79"));
    assert_eq!(b.position(1), 31);
}

#[test]
fn changer_adresse_avec_confirmation() {
    let mut b = BancAssistant::new("adresse", true);
    b.action(Action::Demarrer);
    assert_eq!(b.assistant.page, 1);
    b.champs.adresse = "255".into();
    b.champs.nouvelle_adresse = "1".into(); // déjà prise -> refus
    let maj = b.action(Action::Suivant);
    let c = maj.confirmer.expect("confirmation demandée");
    assert_eq!(c.titre.to_string(), "Changer l'adresse");
    assert!(c.message.to_string().starts_with("Changer l'adresse du module 255 en 001 ?"));
    b.champs.confirme = true;
    b.action(Action::Suivant);
    assert!(texte_assistant(&b.assistant).contains("répond déjà"), "{}", texte_assistant(&b.assistant));
    assert_eq!(b.assistant.page, 1);
    assert!(b.banc.sim.appareil().modules.contains_key(&255));
    b.champs.nouvelle_adresse = "7".into();
    let maj = b.action(Action::Suivant);
    assert!(b.journal().contains("Adresse changée : 255 -> 007 (confirmée)."));
    let modules = b.banc.sim.appareil().modules.keys().copied().collect::<Vec<_>>();
    assert_eq!(modules, [0, 1, 7]);
    assert_eq!(maj.adresse.as_deref(), Some("7"));
    assert_eq!(maj.module_retire, Some(255));
    assert_eq!(b.assistant.page, 3);
    assert_eq!(texte_assistant(&b.assistant), "");
}

#[test]
fn nouvelle_adresse_255_refusee() {
    let mut b = BancAssistant::new("adresse-255", true);
    b.action(Action::Demarrer);
    b.champs.nouvelle_adresse = "255".into();
    b.action(Action::Suivant);
    assert_eq!(texte_assistant(&b.assistant), "6. Adresse de la palette : 0 à 254 (255 = module neuf)");
}

#[test]
fn nombre_de_positions_erreur() {
    let mut b = BancAssistant::new("positions", true);
    b.action(Action::Demarrer);
    b.champs.adresse = "0".into(); // type 1 = 40 positions
    b.champs.nouvelle_adresse = "0".into();
    b.champs.nb_positions = "62".into();
    b.action(Action::Suivant);
    assert_eq!(b.assistant.page, 1);
    assert!(texte_assistant(&b.assistant).contains("Nombre de positions erreur"));
    b.champs.adresse = "9".into(); // personne
    b.champs.nouvelle_adresse = "9".into();
    b.action(Action::Suivant);
    assert!(texte_assistant(&b.assistant).contains("La palette ne répond pas"));
}

#[test]
fn assistant_complet_jusqu_a_palinc_log() {
    let mut b = BancAssistant::new("complet", false);
    b.action(Action::Demarrer);
    // 01 : lecture [?], puis [Suivant] -> 03 et un tour (14 -> 13)
    b.champs.adresse = "0".into();
    let maj = b.action(Action::Lire);
    b.appliquer(&maj);
    assert_eq!(b.champs.nb_positions, "40");
    assert_eq!(b.champs.serie, 0x003F8801.to_string());
    b.champs.grand = false;
    b.champs.i_rot = courant_rotation(false).into();
    let maj = b.action(Action::Suivant);
    b.appliquer(&maj);
    assert_eq!(b.assistant.page, 3);
    assert_eq!(b.position(0), 13);
    assert!(b.journal().contains("un tour (position 14 -> 13). Mesurer le courant en mouvement (< 110 mA)"));
    // 03 : [Suivant] lance la calibration, [STEP], [Suivant] -> 04
    b.action(Action::Suivant);
    assert!(b.assistant.calib_demarree);
    assert_eq!(b.assistant.page, 3);
    b.action(Action::Pas);
    b.action(Action::Suivant);
    assert_eq!(b.assistant.page, 4);
    // 04 : PULSE, position 5, [Suivant] : enregistrée puis position 0
    b.action(Action::Pulse1);
    assert_eq!(b.assistant.pulses1, 1);
    b.champs.position_calib = "5".into();
    b.action(Action::Suivant);
    assert!(b.journal().contains("calibration enregistrée (position lue : 5)"));
    assert_eq!(b.position(0), 0);
    assert!(b.assistant.calib_validee);
    for _ in 0..9 {
        b.action(Action::Pulse2);
    }
    assert_eq!(b.assistant.pulses2, 9);
    // [Redémarrer] -> 05, [Protocoler] -> Palinc.log, retour en 01
    let maj = b.action(Action::Redemarrer);
    b.appliquer(&maj);
    assert_eq!(b.assistant.page, 5);
    assert_eq!(b.champs.protocole.pulses, "9");
    assert_eq!(b.champs.protocole.type_module, "1");
    assert_eq!(b.champs.remarque, "OK");
    b.action(Action::Protocoler);
    assert_eq!(b.assistant.page, 1);
    assert!(!b.assistant.calib_demarree && !b.assistant.calib_validee);
    let octets = std::fs::read(&b.protocole).unwrap();
    let texte: String = octets.iter().map(|&o| o as char).collect(); // Latin-1
    let lignes: Vec<&str> = texte.split("\r\n").collect();
    assert_eq!(lignes[0], tables().palinc.entete_protocole);
    assert_eq!(
        lignes[1],
        "26-10-26,09:05:07 ,  4163585,  1,   0,  9,   <12, < 110,OK                        "
    );
    assert_eq!(lignes[2], "");
    // une 2e ligne : pas de 2e en-tête
    b.champs.remarque = "Pulses hors limites".into();
    b.action(Action::Protocoler);
    let texte = std::fs::read(&b.protocole).unwrap();
    assert_eq!(texte.windows(4).filter(|w| w == b"Date").count(), 1);
}

#[test]
fn pulses_hors_limites() {
    let mut b = BancAssistant::new("pulses", true);
    b.assistant.page = 4;
    b.assistant.calib_validee = true;
    b.assistant.pulses2 = 12;
    b.champs.nb_positions = "62".into(); // limites 7 à 11
    let maj = b.action(Action::Redemarrer);
    assert_eq!(maj.remarque.as_deref(), Some("Pulses hors limites"));
    assert_eq!(b.assistant.page, 5);
}

#[test]
fn precedent_depuis_04_abandonne_la_calibration() {
    let mut b = BancAssistant::new("precedent", true);
    b.assistant.page = 1;
    b.action(Action::Suivant); // module 0, 62 positions -> erreur de type
    b.champs.nb_positions = "40".into();
    b.action(Action::Suivant);
    assert_eq!(b.assistant.page, 3);
    b.action(Action::Suivant);
    b.action(Action::Suivant);
    assert_eq!(b.assistant.page, 4);
    b.action(Action::Precedent);
    assert_eq!(b.assistant.page, 3);
    assert!(!b.assistant.calib_demarree);
    assert!(b.journal().contains("Calibration interrompue avant [Suivant] de la fenêtre 04"));
    b.action(Action::Redemarrer);
    assert_eq!(b.assistant.page, 1);
    b.action(Action::Precedent);
    assert_eq!(b.assistant.page, 0);
}

#[test]
fn position_de_calibration_hors_plage() {
    let mut b = BancAssistant::new("calib", true);
    b.assistant.page = 4;
    b.champs.nb_positions = "40".into();
    b.champs.position_calib = "40".into();
    b.action(Action::Suivant);
    assert_eq!(texte_assistant(&b.assistant), "2. Position 40 hors plage 0-39");
    assert!(!b.assistant.calib_validee);
}

#[test]
fn palinc_log_inaccessible() {
    let mut b = BancAssistant::new("inaccessible", true);
    // un dossier à la place du fichier : écriture impossible
    std::fs::create_dir_all(&b.protocole).unwrap();
    b.assistant.page = 5;
    b.action(Action::Protocoler);
    assert!(texte_assistant(&b.assistant).starts_with("Impossible d'écrire"));
    assert_eq!(b.assistant.page, 5);
}

#[test]
fn adaptateur_debranche_remonte_l_erreur() {
    let mut b = BancAssistant::new("debranche", true);
    b.banc.sim.debrancher();
    let consigner = |_: Message, _: Niveau| {};
    let ctx = Contexte { consigner: &consigner, chemin_protocole: &b.protocole, quand: QUAND };
    let e = b.assistant.executer(Action::Lire, &b.champs, Some(&mut b.banc.bus), &ctx).unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::NotConnected);
}

/// Message de l'assistant rendu en français (vide : aucun message).
fn texte_assistant(a: &Assistant) -> String {
    a.message.as_ref().map(ToString::to_string).unwrap_or_default()
}
