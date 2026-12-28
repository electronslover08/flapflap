//! Trames d'or : garde-fou du protocole et des textes français. Six scénarios
//! complets contre le matériel simulé (horloge virtuelle) ; tout ce qui sort
//! du cœur est comparé à `app/donnees-test/trames_or.json`, enregistré AVANT
//! la conversion des messages en codes :
//! - chaque événement des ports simulés (écriture octet pour octet, RTS, DTR,
//!   BREAK, fin d'émission) avec son instant ;
//! - Palinc.log ;
//! - le journal (texte français rendu et niveau), les alertes, les relectures,
//!   les erreurs rendues par les opérations.
//!
//! Régénérer (seulement si un changement de comportement est voulu et validé) :
//! `FLAPFLAP_ECRIRE_OR=1 cargo test -p flapflap-core --test trames_or`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use flapflap_core::cotapi::{position_minute, ADRESSE_DEFAUT};
use flapflap_core::horloge::{DateHeure, HorlogeVirtuelle};
use flapflap_core::palinc::{Action, Champs};
use flapflap_core::service::*;
use flapflap_core::simulateur::bus::{Bus, ModuleSimule};
use flapflap_core::simulateur::cotapi::Cotapi;
use flapflap_core::simulateur::{Evenement, Temoin};
use flapflap_core::message::Message;
use flapflap_core::Niveau;
use serde_json::{json, Value};

#[derive(Default)]
struct Enregistreur {
    journal: Mutex<Vec<Value>>,
    alertes: Mutex<Vec<Value>>,
    relus: Mutex<Vec<Value>>,
    etats: Mutex<Vec<Value>>,
    progression: Mutex<Vec<String>>,
}

impl Sortie for Enregistreur {
    fn journal(&self, message: &Message, niveau: Niveau) {
        self.journal.lock().unwrap().push(json!([format!("{niveau:?}"), message.to_string()]));
    }
    fn etat(&self, etat: &EtatService) {
        self.etats.lock().unwrap().push(serde_json::to_value(etat).unwrap());
    }
    fn alertes(&self, alertes: &[Message]) {
        self.alertes.lock().unwrap().push(json!(alertes.iter().map(ToString::to_string).collect::<Vec<_>>()));
    }
    fn relu(&self, positions: Option<&[Option<i32>]>) {
        self.relus.lock().unwrap().push(json!(positions));
    }
    fn progression(&self, adresse: Option<u8>) {
        self.progression.lock().unwrap().push(adresse.map_or("-".into(), |a| a.to_string()));
    }
}

struct Banc {
    service: Arc<Service>,
    sortie: Arc<Enregistreur>,
    horloge: Arc<HorlogeVirtuelle>,
    cotapi: Temoin<Cotapi>,
    bus: Temoin<Bus>,
    protocole: PathBuf,
    erreurs: Vec<String>,
}

fn banc(nom: &str, cotapi: Cotapi, bus: Bus) -> Banc {
    let horloge = Arc::new(HorlogeVirtuelle::new());
    let fabrique = Arc::new(FabriqueSimulee { horloge: horloge.clone(), cotapi: Temoin::new(cotapi), bus: Temoin::new(bus) });
    let (cotapi, bus) = (fabrique.cotapi.clone(), fabrique.bus.clone());
    let sortie = Arc::new(Enregistreur::default());
    // un dossier par banc : les deux tests jouent les mêmes scénarios en parallèle
    static NUMERO: AtomicUsize = AtomicUsize::new(0);
    let numero = NUMERO.fetch_add(1, Ordering::Relaxed);
    let dossier = std::env::temp_dir().join(format!("flapflap-or-{nom}-{}-{numero}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dossier);
    let protocole = dossier.join("Palinc.log");
    let service = Arc::new(Service::demarrer(Config {
        fabrique,
        horloge: horloge.clone(),
        sortie: sortie.clone(),
        heure: Arc::new(|| DateHeure { annee: 2026, mois: 11, jour: 16, heure: 9, minute: 5, seconde: 7 }),
        chemin_protocole: protocole.clone(),
    }));
    service.parametres(Parametres { envoi_seul: true, maintenir: false, adresse: ADRESSE_DEFAUT, ..Parametres::default() });
    Banc { service, sortie, horloge, cotapi, bus, protocole, erreurs: Vec::new() }
}

impl Banc {
    fn op(&mut self, op: Operation) -> Option<Resultat> {
        match self.service.executer(op) {
            Ok(r) => Some(r),
            Err(e) => {
                self.erreurs.push(e.to_string());
                None
            }
        }
    }

    fn connecter(&mut self, cible: Cible, bauds: u32, format: &str) {
        self.op(Operation::Connecter(ParametresConnexion { port: PORT_SIMULE.into(), bauds, format: format.into(), cible, rts_emission: false }));
    }

    fn palinc(&mut self, action: Action, champs: &Champs) {
        let r = self.op(Operation::Palinc { action, champs: Box::new(champs.clone()) });
        if let Some(Resultat::Palinc { assistant, maj }) = r {
            // message de l'assistant et confirmation éventuelle : dans le résultat
            let texte = assistant.message.as_ref().map(ToString::to_string).unwrap_or_default();
            self.erreurs.push(format!("assistant: page {} « {} »", assistant.page, texte));
            if let Some(c) = &maj.confirmer {
                self.erreurs.push(format!("confirmer: {} | {}", c.titre, c.message));
            }
            if let Some(i) = &maj.info_module {
                self.erreurs.push(format!("info: {i}"));
            }
        }
    }

    fn tic(&self, secondes: u64) {
        self.service.tic();
        self.horloge.avancer(Duration::from_secs(secondes));
        self.service.tic();
    }

    fn evenements(t: &Temoin<impl flapflap_core::simulateur::Appareil>) -> Value {
        Value::Array(
            t.evenements()
                .into_iter()
                .map(|(instant, e)| {
                    let quoi = match e {
                        Evenement::Ecriture(o) => format!("ecriture {}", o.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")),
                        Evenement::Rts(n) => format!("rts {n}"),
                        Evenement::Dtr(n) => format!("dtr {n}"),
                        Evenement::Break(n) => format!("break {n}"),
                        Evenement::EmissionFinie => "emission finie".into(),
                    };
                    json!([instant.as_millis() as u64, quoi])
                })
                .collect(),
        )
    }

    fn resultat(self) -> Value {
        let palinc = std::fs::read(&self.protocole).map(|o| o.iter().map(|&b| b as char).collect::<String>()).unwrap_or_default();
        let ports = match self.service.lister_ports() {
            Ok(l) => l.iter().map(|p| format!("{} | {}", p.nom, p.description)).collect::<Vec<_>>(),
            Err(e) => vec![e],
        };
        let mut v = json!({
            "ports": ports,
            "cotapi": Banc::evenements(&self.cotapi),
            "bus": Banc::evenements(&self.bus),
            "palinc_log": palinc,
            "journal": *self.sortie.journal.lock().unwrap(),
            "alertes": *self.sortie.alertes.lock().unwrap(),
            "relus": *self.sortie.relus.lock().unwrap(),
            "etats": *self.sortie.etats.lock().unwrap(),
            "progression": self.sortie.progression.lock().unwrap().join(" "),
            "erreurs": self.erreurs,
        });
        // le chemin du dossier temporaire change d'une exécution à l'autre
        remplacer(&mut v, &self.protocole.display().to_string(), "<Palinc.log>");
        let _ = std::fs::remove_dir_all(self.protocole.parent().unwrap());
        v
    }
}

fn remplacer(v: &mut Value, de: &str, vers: &str) {
    match v {
        Value::String(s) if s.contains(de) => *s = s.replace(de, vers),
        Value::Array(a) => a.iter_mut().for_each(|x| remplacer(x, de, vers)),
        Value::Object(o) => o.values_mut().for_each(|x| remplacer(x, de, vers)),
        _ => {}
    }
}

fn depart() -> Vec<i32> {
    let mut p = vec![39, 61, 39, 61, 61, 61, 61, 61];
    p[0] = 14;
    p[1] = position_minute(32).unwrap();
    p[3] = 4;
    p[4] = 15;
    p[7] = 12;
    p
}

fn scenario(nom: &str) -> Value {
    match nom {
        "tableau_relecture" => {
            let mut b = banc(nom, Cotapi::new(20, 1), Bus::default());
            b.service.parametres(Parametres { envoi_seul: false, maintenir: false, adresse: 20, ..Parametres::default() });
            b.connecter(Cible::Tableau, 9600, "7E1");
            b.op(Operation::Afficher { positions: depart(), verifier: true, delai: 13 });
            b.op(Operation::LireEtat);
            b.op(Operation::Effacer);
            b.op(Operation::Reinitialiser);
            b.op(Operation::ChercherTableau);
            b.service.parametres(Parametres { envoi_seul: false, maintenir: true, adresse: 20, ..Parametres::default() });
            b.tic(60);
            b.tic(60);
            b.op(Operation::Deconnecter);
            b.resultat()
        }
        "tableau_envoi_seul" => {
            let mut b = banc(nom, Cotapi::new(20, 1), Bus::default());
            b.connecter(Cible::Tableau, 9600, "7E1");
            b.op(Operation::Afficher { positions: depart(), verifier: true, delai: 13 });
            b.op(Operation::LireEtat);
            b.service.parametres(Parametres { envoi_seul: true, maintenir: true, adresse: 20, ..Parametres::default() });
            b.tic(180);
            b.tic(180);
            b.resultat()
        }
        "tableau_mode_test" => {
            let mut c = Cotapi::new(20, 1);
            c.test_local = true;
            let mut b = banc(nom, c, Bus::default());
            b.service.parametres(Parametres { envoi_seul: false, maintenir: false, adresse: 20, ..Parametres::default() });
            b.connecter(Cible::Tableau, 9600, "7E1");
            b.op(Operation::Afficher { positions: depart(), verifier: false, delai: 13 });
            b.resultat()
        }
        "tableau_muet" => {
            // format faux : la fabrique ouvre un port muet interne, dont les
            // octets ne sont pas enregistrés ici (les mêmes trames le sont par
            // tableau_relecture) ; restent le journal et les erreurs
            let mut b = banc(nom, Cotapi::new(20, 1), Bus::default());
            b.service.parametres(Parametres { envoi_seul: false, maintenir: false, adresse: 20, ..Parametres::default() });
            b.connecter(Cible::Tableau, 9600, "8N1");
            b.op(Operation::LireEtat);
            b.op(Operation::Afficher { positions: vec![99; 8], verifier: false, delai: 13 });
            b.resultat()
        }
        "modules" => {
            let bus = Bus::new([
                (0, ModuleSimule::new(14, 1, [0x01, 0x88, 0x3f, 0x00])),
                (1, ModuleSimule::new(1, 2, [0x02, 0, 0, 0])),
                (255, ModuleSimule::new(0, 2, [0x09, 0, 0, 0])),
            ]);
            let mut b = banc(nom, Cotapi::new(20, 1), bus);
            b.connecter(Cible::Modules, 19200, "8N2");
            let mut c = Champs { adresse: "1".into(), nouvelle_adresse: "1".into(), nb_positions: "62".into(), grand: true, i_repos: "<12".into(), i_rot: "< 170".into(), ..Champs::default() };
            b.palinc(Action::Demarrer, &c);
            b.palinc(Action::Lire, &c);
            b.palinc(Action::Suivant, &c);
            b.palinc(Action::Tourner, &c);
            b.palinc(Action::Suivant, &c);
            b.palinc(Action::Pas, &c);
            b.palinc(Action::Suivant, &c);
            b.palinc(Action::Pulse1, &c);
            c.position_calib = "5".into();
            b.palinc(Action::Suivant, &c);
            for _ in 0..9 {
                b.palinc(Action::Pulse2, &c);
            }
            b.palinc(Action::Redemarrer, &c);
            c.protocole.serie = "4138775".into();
            c.remarque = "OK".into();
            b.palinc(Action::Protocoler, &c);
            b.op(Operation::ChercherModules);
            c.position_essai = "30".into();
            b.palinc(Action::Aller, &c);
            b.palinc(Action::Zero, &c);
            // changement d'adresse : demande de confirmation, puis confirmé
            c.nouvelle_adresse = "7".into();
            b.palinc(Action::Demarrer, &c);
            b.palinc(Action::Suivant, &c);
            c.confirme = true;
            b.palinc(Action::Suivant, &c);
            b.resultat()
        }
        "erreurs" => {
            let mut b = banc(nom, Cotapi::new(20, 1), Bus::default());
            b.op(Operation::Afficher { positions: depart(), verifier: false, delai: 13 });
            b.op(Operation::LireEtat);
            b.op(Operation::Connecter(ParametresConnexion { port: String::new(), bauds: 9600, format: "7E1".into(), cible: Cible::Tableau, rts_emission: false }));
            b.connecter(Cible::Tableau, 9600, "7E1");
            b.connecter(Cible::Tableau, 9600, "7E1");
            b.palinc(Action::Demarrer, &Champs::default());
            b.op(Operation::ChercherModules);
            b.resultat()
        }
        "tableau_pertes" => {
            // réponses amputées (caractère perdu) : relances, puis échec des 3 essais
            let mut c = Cotapi::new(20, 1);
            c.pertes = 2;
            let mut b = banc(nom, c, Bus::default());
            b.service.detail_octets(true);
            b.service.parametres(Parametres { envoi_seul: false, maintenir: false, adresse: 20, ..Parametres::default() });
            b.connecter(Cible::Tableau, 9600, "7E1");
            b.op(Operation::LireEtat);
            b.cotapi.appareil().pertes = 10;
            b.op(Operation::LireEtat);
            b.op(Operation::Afficher { positions: depart(), verifier: true, delai: 13 });
            b.resultat()
        }
        "tableau_autre_adresse" => {
            // tableau en 020, questions en 021 : silence (octets enregistrés)
            let mut b = banc(nom, Cotapi::new(20, 1), Bus::default());
            b.service.detail_octets(true);
            b.service.parametres(Parametres { envoi_seul: false, maintenir: false, adresse: 21, ..Parametres::default() });
            b.connecter(Cible::Tableau, 9600, "7E1");
            b.op(Operation::Afficher { positions: depart(), verifier: true, delai: 13 });
            b.op(Operation::LireEtat);
            b.op(Operation::Effacer);
            b.resultat()
        }
        "tableau_echo" => {
            let mut c = Cotapi::new(20, 1);
            c.echo = true;
            let mut b = banc(nom, c, Bus::default());
            b.service.detail_octets(true);
            b.service.parametres(Parametres { envoi_seul: false, maintenir: false, adresse: 20, ..Parametres::default() });
            b.connecter(Cible::Tableau, 9600, "7E1");
            b.op(Operation::Afficher { positions: depart(), verifier: true, delai: 13 });
            b.op(Operation::Reinitialiser);
            b.resultat()
        }
        "tableau_debranche" => {
            let mut b = banc(nom, Cotapi::new(20, 1), Bus::default());
            b.service.parametres(Parametres { envoi_seul: false, maintenir: false, adresse: 20, ..Parametres::default() });
            b.connecter(Cible::Tableau, 9600, "7E1");
            b.op(Operation::Afficher { positions: depart(), verifier: false, delai: 13 });
            b.cotapi.debrancher();
            b.op(Operation::Afficher { positions: depart(), verifier: false, delai: 13 });
            b.op(Operation::LireEtat);
            b.connecter(Cible::Tableau, 9600, "7E1");
            b.op(Operation::Deconnecter);
            b.resultat()
        }
        "maintien" => {
            // relecture : S0 chaque minute ; redémarrage (PF), silence, adaptateur perdu
            let mut b = banc(nom, Cotapi::new(20, 1), Bus::default());
            b.service.parametres(Parametres { envoi_seul: false, maintenir: true, adresse: 20, ..Parametres::default() });
            b.connecter(Cible::Tableau, 9600, "7E1");
            b.op(Operation::Afficher { positions: depart(), verifier: false, delai: 13 });
            b.op(Operation::Reinitialiser);
            b.tic(60);
            b.tic(60);
            b.cotapi.appareil().adresse = 99;
            b.tic(60);
            b.cotapi.appareil().adresse = 20;
            b.cotapi.debrancher();
            b.tic(60);
            b.tic(60);
            b.resultat()
        }
        "modules_refus" => {
            let mut bus = Bus::new([
                (1, ModuleSimule::new(14, 2, [0x02, 0, 0, 0])),
                (2, ModuleSimule::new(3, 1, [0x03, 0, 0, 0])),
                (255, ModuleSimule::new(0, 2, [0x09, 0, 0, 0])),
            ]);
            bus.echo = true;
            let mut b = banc(nom, Cotapi::new(20, 1), bus);
            b.service.detail_octets(true);
            b.connecter(Cible::Modules, 19200, "8N2");
            let mut c = Champs { adresse: "abc".into(), nouvelle_adresse: "1".into(), nb_positions: "62".into(), grand: true, i_repos: "<12".into(), i_rot: "< 170".into(), ..Champs::default() };
            b.palinc(Action::Demarrer, &c);
            b.palinc(Action::Lire, &c);
            c.adresse = "300".into();
            b.palinc(Action::Lire, &c);
            c.adresse = "9".into();
            b.palinc(Action::Lire, &c);
            b.palinc(Action::Suivant, &c);
            b.palinc(Action::Tourner, &c);
            b.palinc(Action::Pas, &c);
            b.palinc(Action::Aller, &c);
            c.adresse = "1".into();
            c.position_essai = "99".into();
            b.palinc(Action::Aller, &c);
            b.palinc(Action::Redemarrer, &c);
            b.palinc(Action::Demarrer, &c);
            c.nb_positions = "50".into();
            b.palinc(Action::Suivant, &c);
            c.nb_positions = "62".into();
            c.nouvelle_adresse = "255".into();
            b.palinc(Action::Suivant, &c);
            c.nouvelle_adresse = "abc".into();
            b.palinc(Action::Suivant, &c);
            c.nouvelle_adresse = "2".into();
            b.palinc(Action::Suivant, &c);
            c.confirme = true;
            b.palinc(Action::Suivant, &c);
            c.confirme = false;
            c.nouvelle_adresse = "1".into();
            b.palinc(Action::Suivant, &c);
            b.palinc(Action::Precedent, &c);
            b.palinc(Action::Suivant, &c);
            b.palinc(Action::Tourner, &c);
            b.palinc(Action::Suivant, &c);
            b.palinc(Action::Suivant, &c);
            b.palinc(Action::Pulse1, &c);
            c.position_calib = "70".into();
            b.palinc(Action::Suivant, &c);
            c.position_calib = "x".into();
            b.palinc(Action::Suivant, &c);
            c.position_calib = "5".into();
            b.palinc(Action::Suivant, &c);
            for _ in 0..3 {
                b.palinc(Action::Pulse2, &c);
            }
            b.palinc(Action::Redemarrer, &c);
            b.palinc(Action::NePasProtocoler, &c);
            b.palinc(Action::Lire, &c);
            b.bus.appareil().modules.clear();
            b.op(Operation::ChercherModules);
            b.resultat()
        }
        "debranche_break" => {
            // erreur d'entrée-sortie pendant la réinitialisation (BREAK)
            let mut b = banc(nom, Cotapi::new(20, 1), Bus::default());
            b.connecter(Cible::Tableau, 9600, "7E1");
            b.cotapi.debrancher();
            b.op(Operation::Reinitialiser);
            b.op(Operation::Effacer);
            b.resultat()
        }
        "debranche_modules" => {
            // erreur d'entrée-sortie pendant la recherche des modules
            let bus = Bus::new([(1, ModuleSimule::new(14, 2, [0x02, 0, 0, 0]))]);
            let mut b = banc(nom, Cotapi::new(20, 1), bus);
            b.connecter(Cible::Modules, 19200, "8N2");
            b.bus.debrancher();
            b.op(Operation::ChercherModules);
            b.palinc(Action::Lire, &Champs { adresse: "1".into(), ..Champs::default() });
            b.resultat()
        }
        autre => panic!("scénario inconnu : {autre}"),
    }
}

const SCENARIOS: [&str; 14] = [
    "tableau_relecture",
    "tableau_envoi_seul",
    "tableau_mode_test",
    "tableau_muet",
    "modules",
    "erreurs",
    "tableau_pertes",
    "tableau_autre_adresse",
    "tableau_echo",
    "tableau_debranche",
    "maintien",
    "modules_refus",
    "debranche_break",
    "debranche_modules",
];

fn chemin_or() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../donnees-test/trames_or.json")
}

#[test]
fn trames_d_or_inchangees() {
    let obtenu: serde_json::Map<String, Value> = SCENARIOS.iter().map(|s| (s.to_string(), scenario(s))).collect();
    if std::env::var_os("FLAPFLAP_ECRIRE_OR").is_some() {
        let texte = serde_json::to_string_pretty(&Value::Object(obtenu)).unwrap();
        std::fs::write(chemin_or(), texte + "\n").unwrap();
        return;
    }
    let attendu: Value = serde_json::from_str(&std::fs::read_to_string(chemin_or()).expect("donnees-test/trames_or.json")).unwrap();
    if Value::Object(obtenu.clone()) != attendu {
        // pour comparer les deux fichiers avec un outil de diff
        let ecart = std::env::temp_dir().join("trames_or-obtenu.json");
        let _ = std::fs::write(&ecart, serde_json::to_string_pretty(&Value::Object(obtenu.clone())).unwrap() + "\n");
        eprintln!("résultat obtenu écrit dans {}", ecart.display());
    }
    for s in SCENARIOS {
        for partie in ["ports", "cotapi", "bus", "palinc_log", "journal", "alertes", "relus", "etats", "progression", "erreurs"] {
            assert_eq!(obtenu[s][partie], attendu[s][partie], "scénario {s}, {partie}");
        }
    }
}

#[test]
fn deux_executions_identiques() {
    // le banc est déterministe : sinon la comparaison n'aurait pas de sens
    assert_eq!(scenario("tableau_relecture"), scenario("tableau_relecture"));
    assert_eq!(scenario("modules"), scenario("modules"));
    assert_eq!(scenario("maintien"), scenario("maintien"));
    assert_eq!(scenario("modules_refus"), scenario("modules_refus"));
}
