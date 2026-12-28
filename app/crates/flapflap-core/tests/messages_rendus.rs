//! Messages réels du cœur et leur rendu français de référence (`Display`),
//! enregistrés dans app/donnees-test/messages_rendus.json : Vitest vérifie que
//! l'interface rend chacun exactement comme le Rust (src/messages.test.ts).
//! Les scénarios passent par le service sur le matériel simulé (journal,
//! détail des octets, erreurs, assistant) et par les décodeurs du COTAP-I sur
//! toutes leurs valeurs.
//!
//! Régénérer après un changement de messages :
//! `FLAPFLAP_ECRIRE_RENDUS=1 cargo test -p flapflap-core --test messages_rendus`.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use flapflap_core::cotapi::{alertes_etat, decodeur, formater_reponses, ADRESSE_DEFAUT};
use flapflap_core::horloge::{DateHeure, HorlogeVirtuelle};
use flapflap_core::message::Message;
use flapflap_core::palinc::{Action, Champs};
use flapflap_core::reglages::valider_reglages;
use flapflap_core::service::*;
use flapflap_core::simulateur::bus::{Bus, ModuleSimule};
use flapflap_core::simulateur::cotapi::Cotapi;
use flapflap_core::simulateur::Temoin;
use flapflap_core::Niveau;
use serde_json::{json, Value};

#[derive(Default)]
struct Collecte(Mutex<Vec<Message>>);

impl Sortie for Collecte {
    fn journal(&self, message: &Message, _niveau: Niveau) {
        self.0.lock().unwrap().push(message.clone());
    }
    fn etat(&self, _etat: &EtatService) {}
    fn alertes(&self, alertes: &[Message]) {
        self.0.lock().unwrap().extend_from_slice(alertes);
    }
    fn relu(&self, _positions: Option<&[Option<i32>]>) {}
    fn progression(&self, _adresse: Option<u8>) {}
}

fn service(cotapi: Cotapi, bus: Bus) -> (Service, Arc<Collecte>, Temoin<Cotapi>) {
    let horloge = Arc::new(HorlogeVirtuelle::new());
    let fabrique = Arc::new(FabriqueSimulee { horloge: horloge.clone(), cotapi: Temoin::new(cotapi), bus: Temoin::new(bus) });
    let temoin = fabrique.cotapi.clone();
    let sortie = Arc::new(Collecte::default());
    let dossier = std::env::temp_dir().join(format!("flapflap-rendus-{}", std::process::id()));
    let s = Service::demarrer(Config {
        fabrique,
        horloge,
        sortie: sortie.clone(),
        heure: Arc::new(|| DateHeure { annee: 2026, mois: 11, jour: 16, heure: 9, minute: 5, seconde: 7 }),
        chemin_protocole: dossier.join("Palinc.log"),
    });
    (s, sortie, temoin)
}

fn connexion(cible: Cible, bauds: u32, format: &str) -> Operation {
    Operation::Connecter(ParametresConnexion { port: PORT_SIMULE.into(), bauds, format: format.into(), cible, rts_emission: false })
}

fn messages() -> Vec<Message> {
    let mut tout: Vec<Message> = Vec::new();
    let garder = |r: Result<Resultat, Message>, tout: &mut Vec<Message>| match r {
        Err(e) => tout.push(e),
        Ok(Resultat::Palinc { assistant, maj }) => {
            tout.extend(assistant.message);
            tout.extend(maj.info_module);
            if let Some(c) = maj.confirmer {
                tout.extend([c.titre, c.message]);
            }
        }
        Ok(_) => {}
    };

    // tableau : relecture, détail des octets, réponses amputées, mode TEST
    let mut c = Cotapi::new(ADRESSE_DEFAUT, 1);
    c.pertes = 1;
    c.echo = true;
    let (s, sortie, temoin) = service(c, Bus::default());
    s.detail_octets(true);
    s.parametres(Parametres { envoi_seul: false, maintenir: false, adresse: ADRESSE_DEFAUT, ..Parametres::default() });
    garder(s.executer(Operation::Afficher { positions: vec![0; 8], verifier: false, delai: 13 }), &mut tout);
    garder(s.executer(connexion(Cible::Tableau, 9600, "7X1")), &mut tout);
    garder(s.executer(connexion(Cible::Tableau, 9600, "7E1")), &mut tout);
    garder(s.executer(connexion(Cible::Tableau, 9600, "7E1")), &mut tout);
    garder(s.executer(Operation::Afficher { positions: vec![14, 1, 39, 4, 15, 14, 8, 12], verifier: true, delai: 13 }), &mut tout);
    garder(s.executer(Operation::Afficher { positions: vec![99; 8], verifier: false, delai: 13 }), &mut tout);
    garder(s.executer(Operation::LireEtat), &mut tout);
    temoin.appareil().test_local = true;
    garder(s.executer(Operation::Afficher { positions: vec![14, 1, 39, 4, 15, 14, 8, 12], verifier: false, delai: 13 }), &mut tout);
    garder(s.executer(Operation::Effacer), &mut tout);
    garder(s.executer(Operation::Reinitialiser), &mut tout);
    temoin.debrancher();
    garder(s.executer(Operation::LireEtat), &mut tout);
    garder(s.executer(Operation::Palinc { action: Action::Demarrer, champs: Box::default() }), &mut tout);
    tout.extend(s.lister_ports().unwrap().into_iter().filter_map(|p| match p.description {
        flapflap_core::message::Param::Message(m) => Some(*m),
        _ => None,
    }));
    tout.extend(sortie.0.lock().unwrap().drain(..));

    // modules : assistant complet et refus
    let bus = Bus::new([
        (1, ModuleSimule::new(14, 2, [0x02, 0, 0, 0])),
        (2, ModuleSimule::new(3, 1, [0x03, 0, 0, 0])),
        (255, ModuleSimule::new(0, 2, [0x09, 0, 0, 0])),
    ]);
    let (s, sortie, _) = service(Cotapi::new(ADRESSE_DEFAUT, 1), bus);
    s.detail_octets(true);
    garder(s.executer(connexion(Cible::Modules, 19200, "8N2")), &mut tout);
    garder(s.executer(Operation::ChercherModules), &mut tout);
    let mut champs = Champs { adresse: "abc".into(), nouvelle_adresse: "2".into(), nb_positions: "62".into(), grand: true, ..Champs::default() };
    let palinc = |a: Action, c: &Champs, tout: &mut Vec<Message>| {
        garder(s.executer(Operation::Palinc { action: a, champs: Box::new(c.clone()) }), tout)
    };
    palinc(Action::Demarrer, &champs, &mut tout);
    palinc(Action::Lire, &champs, &mut tout);
    champs.adresse = "9".into();
    palinc(Action::Lire, &champs, &mut tout);
    palinc(Action::Tourner, &champs, &mut tout);
    champs.adresse = "1".into();
    palinc(Action::Lire, &champs, &mut tout);
    palinc(Action::Suivant, &champs, &mut tout);
    champs.confirme = true;
    palinc(Action::Suivant, &champs, &mut tout);
    champs.nouvelle_adresse = "1".into();
    palinc(Action::Suivant, &champs, &mut tout);
    palinc(Action::Suivant, &champs, &mut tout);
    palinc(Action::Suivant, &champs, &mut tout);
    champs.position_calib = "70".into();
    palinc(Action::Suivant, &champs, &mut tout);
    champs.position_calib = "5".into();
    palinc(Action::Suivant, &champs, &mut tout);
    palinc(Action::Pas, &champs, &mut tout);
    palinc(Action::Zero, &champs, &mut tout);
    champs.position_essai = "99".into();
    palinc(Action::Aller, &champs, &mut tout);
    champs.position_essai = "30".into();
    palinc(Action::Aller, &champs, &mut tout);
    tout.extend(sortie.0.lock().unwrap().drain(..));

    // décodeurs du COTAP-I sur toutes les valeurs, réponses et alertes
    for q in ["S0", "S1", "S2", "S3", "S4"] {
        for c in '@'..='_' {
            tout.extend(decodeur(q).unwrap()(c));
        }
    }
    let q: Vec<String> = ["S0", "S1", "S3", "S4", "R4", "R3", "R2", "R1", "N0"].iter().map(|s| s.to_string()).collect();
    let r: Vec<String> =
        ["S0_", "S1G", "S3\\", "S4N", "R4246666666\n2466666", "R3O\"20?7;", "R2@@@@@@@@", "R100010000", "N020"]
            .iter()
            .map(|s| s.to_string())
            .collect();
    tout.extend(formater_reponses(&q, &r));
    tout.extend(formater_reponses(&q, &r[..3]));
    tout.extend(alertes_etat(&q, &r));
    let (_, e) = valider_reglages(&json!({"port": 3, "adresse": 300, "composition": {"heure": 99}}));
    tout.extend(e);
    tout.extend(valider_reglages(&json!([])).1);
    tout
}

fn rendus() -> Value {
    let mut vus = std::collections::BTreeSet::new();
    let mut liste = Vec::new();
    for m in messages() {
        let cle = serde_json::to_string(&m).unwrap();
        if vus.insert(cle) {
            liste.push(json!({ "message": m, "rendu": m.to_string() }));
        }
    }
    Value::Array(liste)
}

fn chemin() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../donnees-test/messages_rendus.json")
}

#[test]
fn messages_rendus_pour_l_interface() {
    let obtenu = rendus();
    let n = obtenu.as_array().map_or(0, Vec::len);
    assert!(n > 150, "{n} messages seulement");
    if std::env::var_os("FLAPFLAP_ECRIRE_RENDUS").is_some() {
        std::fs::write(chemin(), serde_json::to_string_pretty(&obtenu).unwrap() + "\n").unwrap();
        return;
    }
    let attendu: Value = serde_json::from_str(&std::fs::read_to_string(chemin()).expect("messages_rendus.json")).unwrap();
    assert!(obtenu == attendu, "messages changés : FLAPFLAP_ECRIRE_RENDUS=1 cargo test -p flapflap-core --test messages_rendus");
}
