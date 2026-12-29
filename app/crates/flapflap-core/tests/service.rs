//! Le fil série complet contre le matériel simulé, horloge virtuelle.
//! Reprend TestTableau et TestModules (test_fia_gui.py) au niveau des
//! opérations : ce que fait chaque bouton, sans fenêtre.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use flapflap_core::cotapi::{position_minute, ADRESSE_DEFAUT};
use flapflap_core::horloge::{DateHeure, Horloge, HorlogeVirtuelle};
use flapflap_core::palinc::{Action, Champs};
use flapflap_core::service::*;
use flapflap_core::simulateur::bus::{Bus, ModuleSimule};
use flapflap_core::simulateur::cotapi::Cotapi;
use flapflap_core::simulateur::{Appareil, Temoin};
use flapflap_core::message::Message;
use flapflap_core::Niveau;

type Relu = Option<Vec<Option<i32>>>;
type Rappel = Arc<dyn Fn(&str, &Service) + Send + Sync>;

/// Enregistre tout ce que le service signale.
#[derive(Default)]
struct Enregistreur {
    journal: Mutex<Vec<(String, Niveau)>>,
    etats: Mutex<Vec<EtatService>>,
    alertes: Mutex<Vec<Vec<String>>>,
    relus: Mutex<Vec<Relu>>,
    progression: Mutex<Vec<Option<u8>>>,
    /// Appelé à chaque ligne du journal (depuis le fil série).
    rappel: Mutex<Option<Rappel>>,
    service: OnceLock<Arc<Service>>,
}

impl Sortie for Enregistreur {
    fn journal(&self, message: &Message, niveau: Niveau) {
        let texte = message.to_string();
        let texte = texte.as_str();
        self.journal.lock().unwrap().push((texte.to_owned(), niveau));
        // rappel cloné hors du verrou : il peut écrire lui-même au journal
        let rappel = self.rappel.lock().unwrap().clone();
        if let (Some(r), Some(s)) = (rappel, self.service.get()) {
            r(texte, s);
        }
    }
    fn etat(&self, etat: &EtatService) {
        self.etats.lock().unwrap().push(etat.clone());
    }
    fn alertes(&self, alertes: &[Message]) {
        self.alertes.lock().unwrap().push(alertes.iter().map(ToString::to_string).collect());
    }
    fn relu(&self, positions: Option<&[Option<i32>]>) {
        self.relus.lock().unwrap().push(positions.map(<[_]>::to_vec));
    }
    fn progression(&self, adresse: Option<u8>) {
        self.progression.lock().unwrap().push(adresse);
    }
}

struct Banc {
    service: Arc<Service>,
    sortie: Arc<Enregistreur>,
    horloge: Arc<HorlogeVirtuelle>,
    cotapi: Temoin<Cotapi>,
    bus: Temoin<Bus>,
    protocole: PathBuf,
}

impl Drop for Banc {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.protocole.parent().unwrap());
    }
}

fn modules_de_test() -> Bus {
    Bus::new([
        (0, ModuleSimule::new(14, 1, [0x01, 0x88, 0x3f, 0x00])),
        (1, ModuleSimule::new(1, 2, [0x02, 0, 0, 0])),
        (255, ModuleSimule::new(0, 2, [0x09, 0, 0, 0])),
    ])
}

fn banc(cotapi: Cotapi, bus: Bus) -> Banc {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let horloge = Arc::new(HorlogeVirtuelle::new());
    let fabrique = Arc::new(FabriqueSimulee {
        horloge: horloge.clone(),
        cotapi: Temoin::new(cotapi),
        bus: Temoin::new(bus),
    });
    let (cotapi, bus) = (fabrique.cotapi.clone(), fabrique.bus.clone());
    let sortie = Arc::new(Enregistreur::default());
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let protocole = std::env::temp_dir()
        .join(format!("flapflap-service-{}-{n}", std::process::id()))
        .join("Palinc.log");
    let service = Arc::new(Service::demarrer(Config {
        fabrique,
        horloge: horloge.clone(),
        sortie: sortie.clone(),
        heure: Arc::new(|| DateHeure { annee: 2026, mois: 10, jour: 26, heure: 9, minute: 5, seconde: 7 }),
        chemin_protocole: protocole.clone(),
    }));
    let _ = sortie.service.set(service.clone());
    // comme les tests Python : maintien désactivé sauf demande
    service.parametres(Parametres { envoi_seul: true, maintenir: false, adresse: ADRESSE_DEFAUT, ..Parametres::default() });
    Banc { service, sortie, horloge, cotapi, bus, protocole }
}

fn cotapi(adresse: u8, faces: usize) -> Cotapi {
    Cotapi::new(adresse, faces)
}

impl Banc {
    fn parametres(&self, envoi_seul: bool, maintenir: bool, adresse: u8) {
        self.service.parametres(Parametres { envoi_seul, maintenir, adresse, ..Parametres::default() });
    }

    fn connecter(&self, cible: Cible, bauds: u32, format: &str) -> Result<Resultat, String> {
        self.service.executer(Operation::Connecter(ParametresConnexion {
            port: PORT_SIMULE.into(),
            bauds,
            format: format.into(),
            cible,
            rts_emission: false,
        }))
        .map_err(|e| e.to_string())
    }

    fn connecter_tableau(&self, envoi_seul: bool) {
        self.parametres(envoi_seul, false, ADRESSE_DEFAUT);
        self.connecter(Cible::Tableau, 9600, "7E1").unwrap();
        assert!(self.service.etat().connecte, "{}", self.journal());
    }

    fn connecter_modules(&self) {
        self.connecter(Cible::Modules, 19200, "8N2").unwrap();
        assert!(self.service.etat().connecte, "{}", self.journal());
    }

    fn afficher(&self, positions: [i32; 8], verifier: bool) -> Result<Resultat, String> {
        self.service
            .executer(Operation::Afficher { positions: positions.to_vec(), verifier, delai: 13 })
            .map_err(|e| e.to_string())
    }

    fn journal(&self) -> String {
        self.sortie.journal.lock().unwrap().iter().map(|l| l.0.clone()).collect::<Vec<_>>().join("\n")
    }

    fn relu(&self) -> [Option<i32>; 8] {
        let relus = self.sortie.relus.lock().unwrap();
        relus.last().unwrap().as_ref().expect("relecture illisible").as_slice().try_into().unwrap()
    }

    fn niveau(&self, extrait: &str) -> Option<Niveau> {
        self.sortie.journal.lock().unwrap().iter().find(|l| l.0.contains(extrait)).map(|l| l.1)
    }

    fn palinc(&self, action: Action, champs: &Champs) -> (flapflap_core::palinc::Assistant, flapflap_core::palinc::Maj) {
        match self.service.executer(Operation::Palinc { action, champs: Box::new(champs.clone()) }).unwrap() {
            Resultat::Palinc { assistant, maj } => (assistant, *maj),
            r => panic!("{r:?}"),
        }
    }
}

const NEUTRE: [i32; 8] = [39, 61, 39, 61, 61, 61, 61, 61];

fn depart(h: i32, m: i64) -> [i32; 8] {
    let mut p = NEUTRE;
    p[0] = h;
    p[1] = position_minute(m).unwrap();
    p
}

// ------------------------------------------------------------------ tableau
/// Vrai tableau, 24.12.2026 à 20:28 : R2 = « U]&*:+2. » et 8 accents graves
/// pour la face 2 absente. FlapFlap jetait toute la réponse.
#[test]
fn relecture_du_vrai_tableau() {
    let mut c = cotapi(20, 2);
    c.comme_sierre = true;
    let b = banc(c, Bus::default());
    b.connecter_tableau(false);
    b.service.executer(Operation::LireEtat).unwrap();
    let t = b.journal();
    assert!(!t.contains("pas de réponse complète"), "{t}");
    assert!(t.contains("2 = pas encore contrôlée"), "{t}");

    let envoi = [20, 58, 25, 9, 25, 10, 17, 13];
    b.afficher(envoi, true).unwrap();
    let t = b.journal();
    assert!(t.contains("Envoyé : <SOH><DC2>020<STX><ERP>U]Z*:+2.<EOT>"), "{t}");
    assert!(!t.contains("pas de réponse complète") && !t.contains("code inconnu"), "{t}");
    assert!(t.contains("Toutes les palettes sont en place."), "{t}");
    assert_eq!(b.relu(), envoi.map(Some));
    // la deuxième ligne n'est citée nulle part, AD non plus
    b.service.executer(Operation::LireEtat).unwrap();
    let t = b.journal();
    assert!(t.contains("S0 = 'H' : OK"), "{t}");
    for mot in ["face", "aucun module", "mal positionnée\n", "11111111"] {
        assert!(!t.to_lowercase().contains(mot), "« {mot} » : {t}");
    }
}

// ------------------------------------- codes que le contrôleur rend autrement
/// Le vrai contrôleur de Sierre, qui rend `code` pour la palette 29.
fn sierre_rend(code: char) -> Cotapi {
    let mut c = cotapi(20, 2);
    (c.comme_sierre, c.code_29) = (true, Some(code));
    c
}

const APPRIS: &str = "Nouveau code relu";
/// « R Regio » (palette 29) en catégorie.
const REGIO: [i32; 8] = [20, 58, 25, 29, 25, 10, 17, 13];

/// Le code rendu pour la palette 29 n'est pas connu : quel qu'il soit, il est
/// appris de R3, dit une fois, et reste connu après une reconnexion.
#[test]
fn palette_29_apprise_de_r3() {
    for code in ['?', '@', 'a', '}', '~'] {
        let b = banc(sierre_rend(code), Bus::default());
        b.connecter_tableau(false);
        for _ in 0..2 {
            b.afficher(REGIO, true).unwrap();
            assert_eq!(b.relu(), REGIO.map(Some), "{code}");
        }
        let dit = format!("« {code} » (0x{:02X}) est la palette n° 29 des modules à 62 palettes (envoyée « > »)", code as u32);
        assert!(b.journal().contains(&dit), "{}", b.journal());
        assert_eq!(b.niveau(APPRIS), Some(Niveau::Info));

        b.service.executer(Operation::Deconnecter).unwrap();
        b.connecter_tableau(false);
        b.service.executer(Operation::LireEtat).unwrap(); // rien n'est envoyé sur cette liaison
        assert_eq!(b.relu(), REGIO.map(Some), "{code} après reconnexion");
        let t = b.journal();
        assert_eq!(t.matches(APPRIS).count(), 1, "{t}");
        assert!(!t.contains("code inconnu") && !t.to_lowercase().contains("face"), "{t}");
        assert!(t.contains("'>' -> pos 29 : R Regio"), "{t}");
    }
}

/// Les 62 palettes de la catégorie sont relues juste.
#[test]
fn les_62_positions_de_la_categorie() {
    let b = banc(sierre_rend('?'), Bus::default());
    b.connecter_tableau(false);
    for p in 0..62 {
        let mut envoi = REGIO;
        envoi[3] = p;
        b.afficher(envoi, true).unwrap();
        assert_eq!(b.relu(), envoi.map(Some), "palette {p}");
    }
    assert_eq!(b.journal().matches(APPRIS).count(), 1);
}

#[test]
fn rien_n_est_appris_sans_preuve() {
    let lire = |b: &Banc| {
        b.service.executer(Operation::LireEtat).unwrap();
        assert!(!b.journal().contains(APPRIS), "{}", b.journal());
        b.relu()
    };
    // rien envoyé depuis la connexion
    let b = banc(sierre_rend('?'), Bus::default());
    b.cotapi.appareil().definir_affichage(&["U]Z>:+2.", "        "]);
    b.connecter_tableau(false);
    assert_eq!(lire(&b)[3], None);
    assert!(b.journal().contains("'?' -> pos None : code inconnu"), "le code est montré : {}", b.journal());

    // le contrôleur a autre chose en mémoire : une seule palette connue suffit
    b.afficher([20, 58, 25, 9, 25, 10, 17, 13], false).unwrap();
    b.cotapi.appareil().definir_affichage(&["T]Z>:+2.", "        "]);
    assert_eq!(lire(&b)[3], None);

    // l'envoi d'avant la déconnexion ne compte plus
    b.afficher(REGIO, false).unwrap();
    b.service.executer(Operation::Deconnecter).unwrap();
    b.connecter_tableau(false);
    assert_eq!(lire(&b)[3], None);

    // mode TEST : le contrôleur ignore l'envoi, sa mémoire est l'ancienne
    let b = banc(sierre_rend('?'), Bus::default());
    b.cotapi.appareil().definir_affichage(&["U]Z>:+2.", "        "]);
    b.cotapi.appareil().test_local = true;
    b.connecter_tableau(false);
    b.afficher([20, 58, 25, 9, 25, 10, 17, 13], false).unwrap();
    assert_eq!(lire(&b)[3], None);

    // plus de la moitié des modules à la fois
    let b = banc(sierre_rend('?'), Bus::default());
    b.connecter_tableau(false);
    b.afficher([20, 29, 25, 29, 29, 29, 29, 13], false).unwrap();
    assert_eq!(lire(&b)[3], None);

    // un code des tables garde son sens, même rendu pour une autre palette
    let b = banc(sierre_rend('_'), Bus::default());
    b.connecter_tableau(false);
    b.afficher(REGIO, false).unwrap();
    assert_eq!(lire(&b)[3], Some(60));

    // « ` » : module pas relu
    let b = banc(sierre_rend('`'), Bus::default());
    b.connecter_tableau(false);
    b.afficher(REGIO, false).unwrap();
    assert_eq!(lire(&b)[3], None);
    assert!(b.journal().contains("module pas relu par le contrôleur"), "{}", b.journal());
}

/// Seules les lignes qui commencent par « ! » sont en alerte : ailleurs, c'est
/// le code de la palette 0.
#[test]
fn le_code_de_la_palette_0_n_est_pas_une_alerte() {
    let b = banc(cotapi(20, 1), Bus::default());
    b.connecter_tableau(false);
    b.afficher([20, 0, 39, 0, 61, 61, 61, 61], true).unwrap();
    for ligne in ["codes « U! !", "'!' -> pos 0"] {
        assert_eq!(b.niveau(ligne), Some(Niveau::Info), "{ligne} : {}", b.journal());
    }
    b.cotapi.appareil().definir_configuration("46466662");
    b.service.executer(Operation::LireEtat).unwrap();
    assert_eq!(b.niveau("! attendu pour Sierre"), Some(Niveau::Alerte));
}

#[test]
fn envoi_seul_aucune_question_et_maintien() {
    let b = banc(cotapi(20, 1), Bus::default());
    b.connecter_tableau(true);
    assert!(b.journal().contains("Liaison « envoi seul » : aucune question n'est envoyée au tableau."));
    let mut p = depart(7, 5);
    p[3] = 14; // RX + œil
    b.afficher(p, true).unwrap(); // vérification impossible en envoi seul : ignorée
    assert_eq!(b.cotapi.appareil().affiche()[0], "HF /    ");
    p[1] = position_minute(32).unwrap();
    b.afficher(p, false).unwrap();
    assert_eq!(b.cotapi.appareil().affiche()[0], "H\" /    ");
    p[3] = 61;
    b.afficher(p, false).unwrap();
    assert_eq!(b.cotapi.appareil().affiche()[0], "H\"      ");
    assert_eq!(b.cotapi.appareil().questions, 0);
    assert_eq!(b.cotapi.appareil().breaks, 0); // jamais de BREAK
    assert!(!b.journal().contains("Vérification"));
    // maintien : l'affichage est renvoyé toutes les 3 min, toujours sans question
    b.cotapi.appareil().definir_affichage(&["HF      "]);
    b.parametres(true, true, ADRESSE_DEFAUT);
    b.service.tic();
    b.horloge.avancer(Duration::from_secs(179));
    b.service.tic();
    assert_eq!(b.cotapi.appareil().recus.len(), 3, "pas encore");
    b.horloge.avancer(Duration::from_secs(1));
    b.service.tic();
    let sim = b.cotapi.appareil();
    assert_eq!(sim.recus.len(), 4);
    assert_eq!(sim.recus[2], sim.recus[3]);
    assert_eq!(sim.affiche()[0], "H\"      ");
    assert_eq!(sim.questions, 0);
    drop(sim);
    assert!(b.journal().contains("Maintien : affichage renvoyé (évite la mise au neutre après 8 min)."));
    // et encore 3 min plus tard
    b.horloge.avancer(Duration::from_secs(180));
    b.service.tic();
    assert_eq!(b.cotapi.appareil().recus.len(), 5);
}

#[test]
fn lire_l_etat_en_envoi_seul() {
    let b = banc(cotapi(20, 1), Bus::default());
    b.connecter_tableau(true);
    b.service.executer(Operation::LireEtat).unwrap();
    // M2 seul, puis une question par message (S0 S1 S2 S3 S4 R4 R3 R2 R1)
    assert_eq!(b.cotapi.appareil().questions, 10);
    assert!(b.journal().contains("Lecture de l'état du tableau 020..."));
    assert!(b.journal().contains("R2 (palettes réellement affichées)"));
    assert_eq!(b.sortie.relus.lock().unwrap().len(), 1);
}

#[test]
fn connexion_en_relecture_avec_echo() {
    let mut c = cotapi(20, 2);
    c.echo = true;
    let b = banc(c, Bus::default());
    b.connecter_tableau(false);
    let j = b.journal();
    assert!(j.contains("Port COM-SIM ouvert (9600 bauds, 7E1) - cible : Tableau (contrôleur COTAP-I)."));
    assert!(j.contains("« 46466666 »"));
    assert!(j.contains("PF"));
    assert_eq!(b.niveau("Port COM-SIM ouvert"), Some(Niveau::Ok));
    assert_eq!(b.cotapi.appareil().questions, 6); // M2, puis S0 S1 S3 S4 R4 un par message
}

#[test]
fn alerte_mode_test() {
    let mut c = cotapi(20, 2);
    c.test_local = true;
    let b = banc(c, Bus::default());
    b.connecter_tableau(false);
    let alertes = b.sortie.alertes.lock().unwrap().last().cloned().unwrap();
    assert!(alertes.iter().any(|a| a.contains("mode TEST")), "{alertes:?}");
    b.afficher(depart(8, 0), false).unwrap();
    assert!(b.journal().contains("Le texte va être ignoré tant que le contrôleur est en mode TEST"));
    assert_eq!(b.cotapi.appareil().affiche(), ["        ", "        "]);
}

#[test]
fn afficher_verifier_et_relire() {
    let mut c = cotapi(20, 2);
    c.echo = true;
    let b = banc(c, Bus::default());
    b.connecter_tableau(false);
    let t0 = b.horloge.maintenant();
    b.afficher([14, 1, 39, 17, 15, 61, 22, 26], true).unwrap();
    // R4 sur 2 lignes : seule la face 1 est envoyée
    assert_eq!(b.cotapi.appareil().affiche(), ["O\" 20 7;", "        "]);
    assert!(b.journal().contains("Envoyé : <SOH><DC2>020<STX><ERP>O\"<_>20<_>7;<EOT>"));
    assert!(b.journal().contains("Vérification dans 13 s (rotation des palettes)..."));
    assert!(b.horloge.maintenant() - t0 >= Duration::from_secs(13));
    assert!(b.journal().contains("Toutes les palettes sont en place."));
    let relu = b.sortie.relus.lock().unwrap().last().cloned().unwrap().unwrap();
    assert_eq!(relu[7], Some(26)); // Lausanne
    assert_eq!(relu[0], Some(14));
}

#[test]
fn delai_de_verification_borne() {
    let b = banc(cotapi(20, 1), Bus::default());
    b.connecter_tableau(false);
    let t0 = b.horloge.maintenant();
    b.service.executer(Operation::Afficher { positions: NEUTRE.to_vec(), verifier: true, delai: 500 }).unwrap();
    assert!(b.journal().contains("Vérification dans 60 s"));
    assert!(b.horloge.maintenant() - t0 < Duration::from_secs(70));
}

#[test]
fn controleur_une_face() {
    let b = banc(cotapi(20, 1), Bus::default());
    b.connecter_tableau(false);
    b.afficher([7, 61, 39, 61, 61, 61, 61, 61], false).unwrap();
    assert_eq!(b.cotapi.appareil().affiche(), ["H       "]);
}

#[test]
fn pas_de_reponse() {
    let b = banc(cotapi(20, 1), Bus::default());
    b.connecter_tableau(false);
    b.parametres(false, false, 21);
    b.service.executer(Operation::LireEtat).unwrap();
    assert!(b.journal().contains("Pas de réponse de l'adresse 021"));
}

#[test]
fn effacer() {
    let b = banc(cotapi(20, 1), Bus::default());
    b.connecter_tableau(false);
    b.cotapi.appareil().definir_affichage(&["OB 20 7;"]);
    b.service.executer(Operation::Effacer).unwrap();
    assert_eq!(b.cotapi.appareil().affiche(), ["        "]);
    assert!(b.journal().contains("Tableau mis au neutre."));
}

#[test]
fn reinitialiser() {
    let b = banc(cotapi(20, 1), Bus::default());
    b.connecter_tableau(true);
    b.service.executer(Operation::Reinitialiser).unwrap();
    assert!(b.journal().contains("BREAK envoyé"));
    assert_eq!(b.cotapi.appareil().breaks, 1);
}

#[test]
fn recherche_puis_arret() {
    let b = banc(cotapi(3, 1), Bus::default());
    b.parametres(false, false, 0);
    b.connecter(Cible::Tableau, 9600, "7E1").unwrap();
    // l'utilisateur reclique dès que le tableau est trouvé
    *b.sortie.rappel.lock().unwrap() = Some(Arc::new(|t: &str, s: &Service| {
        if t.contains("Tableau trouvé à l'adresse 003") {
            assert_eq!(s.etat().recherche, Some(Cible::Tableau)); // bouton « Arrêter »
            s.arreter_recherche();
        }
    }));
    let r = b.service.executer(Operation::ChercherTableau).unwrap();
    assert_eq!(r, Resultat::Adresse(Some(3)));
    let j = b.journal();
    // premier S0 reçu par ce tableau : redémarrage signalé (PF)
    assert!(j.contains("Tableau trouvé à l'adresse 003 (['S0B'])"), "{j}");
    assert!(j.contains("Recherche arrêtée."));
    assert!(j.contains("  ... adresses 000-031"));
    assert!(!j.contains("adresses 032-063"));
    assert_eq!(b.service.etat().recherche, None);
}

#[test]
fn recherche_complete_puis_sans_tableau() {
    let b = banc(cotapi(254, 1), Bus::default());
    b.parametres(false, false, 0);
    b.connecter(Cible::Tableau, 9600, "7E1").unwrap();
    assert_eq!(b.service.executer(Operation::ChercherTableau).unwrap(), Resultat::Adresse(Some(254)));
    // 8 messages « ... adresses » de 32 adresses, le dernier « 224-255 »
    assert_eq!(b.journal().matches("  ... adresses").count(), 8);
    assert!(b.journal().contains("  ... adresses 224-255"));
    // mauvaise vitesse : personne ne répond
    b.service.executer(Operation::Deconnecter).unwrap();
    b.connecter(Cible::Tableau, 4800, "7E1").unwrap();
    assert_eq!(b.service.executer(Operation::ChercherTableau).unwrap(), Resultat::Adresse(None));
    assert!(b.journal().contains("Aucun tableau n'a répondu : essaie une autre vitesse/format."));
}

#[test]
fn maintien_en_relecture_renvoie_apres_redemarrage() {
    let b = banc(cotapi(20, 1), Bus::default());
    b.connecter_tableau(false);
    b.afficher(depart(7, 0), false).unwrap();
    // le tableau redémarre (PF) et perd son image
    b.cotapi.appareil().break_recu(Duration::from_millis(250));
    b.cotapi.appareil().definir_affichage(&["        "]);
    b.parametres(false, true, ADRESSE_DEFAUT);
    b.service.tic(); // replanification traitée avant d'avancer l'horloge
    b.horloge.avancer(Duration::from_secs(60));
    b.service.tic();
    assert!(b.journal().contains("Maintien : S0='B' -> texte renvoyé."), "{}", b.journal());
    assert_eq!(b.cotapi.appareil().affiche(), ["HA      "]); // 7:00
    // minute suivante : S0 = '@', rien à renvoyer
    let recus = b.cotapi.appareil().recus.len();
    b.horloge.avancer(Duration::from_secs(60));
    b.service.tic();
    assert_eq!(b.cotapi.appareil().recus.len(), recus + 1);
}

#[test]
fn operation_refusee_pendant_une_autre() {
    let b = banc(cotapi(20, 1), Bus::default());
    b.connecter_tableau(false);
    let refus = Arc::new(Mutex::new(Vec::new()));
    let r2 = refus.clone();
    *b.sortie.rappel.lock().unwrap() = Some(Arc::new(move |t: &str, s: &Service| {
        if t.starts_with("Vérification dans") {
            r2.lock().unwrap().push(s.executer(Operation::Effacer).map_err(|e| e.to_string()));
            r2.lock().unwrap().push(s.executer(Operation::Deconnecter).map_err(|e| e.to_string()));
        }
    }));
    b.afficher(NEUTRE, true).unwrap();
    let refus = refus.lock().unwrap();
    assert_eq!(refus[0], Err("Une opération est déjà en cours.".into()));
    assert_eq!(refus[1], Err("Opération en cours : attends qu'elle se termine.".into()));
    assert!(b.service.etat().connecte);
    assert!(!b.service.etat().occupe);
    // l'état « occupé » a été publié puis levé
    let etats = b.sortie.etats.lock().unwrap();
    assert!(etats.iter().any(|e| e.occupe) && !etats.last().unwrap().occupe);
}

/// Mise à jour : jamais pendant une opération, jamais modules connectés
/// (calibration en plusieurs opérations) ; sinon port fermé, plus aucune
/// opération acceptée, et tout redevient possible si l'installation échoue.
#[test]
fn arret_reserve_pour_une_mise_a_jour() {
    let b = banc(cotapi(20, 1), modules_de_test());
    b.connecter_tableau(false);
    let refus = Arc::new(Mutex::new(Vec::new()));
    let r2 = refus.clone();
    *b.sortie.rappel.lock().unwrap() = Some(Arc::new(move |t: &str, s: &Service| {
        if t.starts_with("Vérification dans") {
            r2.lock().unwrap().push(s.reserver_arret().map_err(|e| e.cle));
        }
    }));
    b.afficher(NEUTRE, true).unwrap();
    assert_eq!(*refus.lock().unwrap(), [Err("maj.attendre_fin".to_owned())]);
    assert!(b.service.etat().connecte, "l'opération en cours n'a pas été coupée");

    b.service.reserver_arret().unwrap();
    let e = b.service.etat();
    assert!(!e.connecte && e.occupe);
    assert!(b.connecter(Cible::Tableau, 9600, "7E1").is_err());
    assert_eq!(b.service.reserver_arret().unwrap_err().cle, "maj.attendre_fin");
    b.service.liberer_arret();
    assert!(!b.service.etat().occupe);

    b.connecter_modules();
    assert_eq!(b.service.reserver_arret().unwrap_err().cle, "maj.modules_connectes");
    assert!(b.service.etat().connecte && !b.service.etat().occupe);
}

#[test]
fn perte_de_liaison() {
    let b = banc(cotapi(20, 1), Bus::default());
    b.connecter_tableau(true);
    b.parametres(true, true, ADRESSE_DEFAUT);
    // adaptateur débranché : le port simulé du COTAP-I échoue
    // adaptateur débranché (le témoin de la fabrique est celui du port ouvert)
    b.cotapi.debrancher();
    let erreur = b.afficher(NEUTRE, false).unwrap_err();
    assert!(erreur.starts_with("Affichage : erreur"), "{erreur}");
    assert!(b.journal().contains("Liaison série perdue : reconnecte-toi."));
    let e = b.service.etat();
    assert!(!e.connecte && e.cible.is_none());
    // plus de maintien
    b.horloge.avancer(Duration::from_secs(600));
    b.service.tic();
    assert!(!b.journal().contains("Maintien"));
}

#[test]
fn erreurs_de_connexion() {
    let b = banc(cotapi(20, 1), Bus::default());
    let vide = b.service.executer(Operation::Connecter(ParametresConnexion {
        port: " ".into(),
        bauds: 9600,
        format: "7E1".into(),
        cible: Cible::Tableau,
        rts_emission: false,
    }));
    assert_eq!(vide.map_err(|e| e.to_string()), Err("Choisis un port série.".into()));
    assert_eq!(
        b.connecter(Cible::Tableau, 9600, "7X1"),
        Err("Impossible d'ouvrir COM-SIM : format série attendu du type 7E1 ou 8N1".into())
    );
    assert!(!b.service.etat().connecte);
    // mauvaise vitesse : le port s'ouvre, le tableau ne répond pas
    b.parametres(false, false, ADRESSE_DEFAUT);
    b.connecter(Cible::Tableau, 19200, "7E1").unwrap();
    assert!(b.journal().contains("Pas de réponse de l'adresse 020"));
    assert_eq!(b.connecter(Cible::Tableau, 9600, "7E1"), Err("Déjà connecté : [Déconnecter] d'abord.".into()));
    b.service.executer(Operation::Deconnecter).unwrap();
    assert!(b.journal().ends_with("Déconnecté."));
    assert!(!b.service.etat().connecte);
}

#[test]
fn detail_des_octets_pendant_la_liaison() {
    let b = banc(cotapi(20, 1), Bus::default());
    b.connecter_tableau(true);
    b.afficher(NEUTRE, false).unwrap();
    assert_eq!(b.niveau("  -> <SOH>"), None);
    b.service.detail_octets(true);
    b.afficher(NEUTRE, false).unwrap();
    assert_eq!(b.niveau("  -> <SOH><DC2>020<STX><ERP>"), Some(Niveau::Octets));
}

#[test]
fn trame_composee() {
    let (lisible, hexa) = composer(&[7, 61, 39, 61, 61, 61, 61, 61], 20).unwrap();
    assert_eq!(lisible, "<SOH><DC2>020<STX><ERP>H<_><_><_><_><_><_><_><EOT>");
    assert_eq!(hexa, "01 12 30 32 30 02 0C 48 20 20 20 20 20 20 20 04");
    assert!(composer(&[40, 61, 39, 61, 61, 61, 61, 61], 20).is_err());
}

// ------------------------------------------------------------------ modules
#[test]
fn modules_chercher_lire_aller() {
    let mut bus = modules_de_test();
    bus.echo = true;
    let b = banc(cotapi(20, 1), bus);
    b.connecter_modules();
    assert!(b.journal().contains("Mode modules : le contrôleur COTAP-I doit être retiré du bus."));
    match b.service.executer(Operation::ChercherModules).unwrap() {
        Resultat::Modules { lignes, unique, .. } => {
            let adresses: Vec<u8> = lignes.iter().map(|l| l.adresse).collect();
            assert_eq!(adresses, [0, 1, 255]);
            assert_eq!(lignes[1].type_texte.to_string(), "2 (62 palettes)");
            assert_eq!(unique, None);
        }
        r => panic!("{r:?}"),
    }
    let progression = b.sortie.progression.lock().unwrap().clone();
    assert_eq!(progression.len(), 257);
    assert_eq!(progression.last(), Some(&None));
    assert!(b.journal().contains("Recherche terminée : 3 module(s)."));
    let champs = Champs { adresse: "1".into(), position_essai: "30".into(), ..Champs::default() };
    b.palinc(Action::Aller, &champs);
    let (_, maj) = b.palinc(Action::Lire, &champs);
    assert_eq!(b.bus.appareil().modules[&1].position, 30);
    assert!(maj.info_module.unwrap().to_string().contains("position 30"));
    b.palinc(Action::Pas, &champs);
    assert_eq!(b.bus.appareil().modules[&1].position, 31);
}

#[test]
fn modules_un_seul_et_aucun() {
    let b = banc(cotapi(20, 1), Bus::new([(5, ModuleSimule::new(3, 2, [1, 2, 3, 4]))]));
    b.connecter_modules();
    match b.service.executer(Operation::ChercherModules).unwrap() {
        Resultat::Modules { unique, .. } => assert_eq!(unique, Some(5)),
        r => panic!("{r:?}"),
    }
    b.bus.appareil().modules.clear();
    match b.service.executer(Operation::ChercherModules).unwrap() {
        Resultat::Modules { lignes, assistant, .. } => {
            assert!(lignes.is_empty());
            assert!(texte_assistant(&assistant).starts_with("Aucun module"));
        }
        r => panic!("{r:?}"),
    }
}

#[test]
fn recherche_des_modules_arretee() {
    let b = banc(cotapi(20, 1), modules_de_test());
    b.connecter_modules();
    *b.sortie.rappel.lock().unwrap() = Some(Arc::new(|t: &str, s: &Service| {
        if t.starts_with("Recherche des modules") {
            s.arreter_recherche();
        }
    }));
    match b.service.executer(Operation::ChercherModules).unwrap() {
        Resultat::Modules { lignes, assistant, .. } => {
            assert!(lignes.is_empty());
            assert!(assistant.message.is_none()); // arrêtée : pas de message d'erreur
        }
        r => panic!("{r:?}"),
    }
    assert!(b.journal().contains("Recherche arrêtée : 0 module(s)."));
}

#[test]
fn demarrer_l_assistant() {
    let b = banc(cotapi(20, 1), modules_de_test());
    let champs = Champs::default();
    let (a, _) = b.palinc(Action::Demarrer, &champs);
    assert_eq!((a.page, texte_assistant(&a).as_str()), (0, "Port non ouvert : voir le journal."));
    b.connecter_tableau(true);
    let (a, _) = b.palinc(Action::Demarrer, &champs);
    assert_eq!(texte_assistant(&a), "Le port est connecté au tableau : [Déconnecter] d'abord.");
    b.service.executer(Operation::Deconnecter).unwrap();
    b.connecter_modules();
    let (a, _) = b.palinc(Action::Demarrer, &champs);
    assert_eq!((a.page, texte_assistant(&a).as_str()), (1, ""));
    // l'état de l'assistant est gardé d'une action à l'autre
    let (a, _) = b.palinc(Action::Precedent, &champs);
    assert_eq!(a.page, 0);
}

#[test]
fn assistant_par_le_service_jusqu_a_palinc_log() {
    let b = banc(cotapi(20, 1), modules_de_test());
    b.connecter_modules();
    let mut champs = Champs {
        adresse: "255".into(),
        nouvelle_adresse: "7".into(),
        nb_positions: "62".into(),
        grand: true,
        i_repos: "<12".into(),
        i_rot: "< 170".into(),
        position_calib: "3".into(),
        ..Champs::default()
    };
    b.palinc(Action::Demarrer, &champs);
    let (_, maj) = b.palinc(Action::Suivant, &champs);
    assert!(maj.confirmer.is_some());
    champs.confirme = true;
    let (a, maj) = b.palinc(Action::Suivant, &champs);
    assert_eq!(a.page, 3);
    assert_eq!(maj.adresse.as_deref(), Some("7"));
    champs.adresse = "7".into();
    champs.serie = maj.serie.unwrap();
    b.palinc(Action::Suivant, &champs); // calibration démarrée
    let (a, _) = b.palinc(Action::Suivant, &champs);
    assert_eq!(a.page, 4);
    let (a, _) = b.palinc(Action::Suivant, &champs); // position 3 enregistrée
    assert!(a.calib_validee);
    for _ in 0..8 {
        b.palinc(Action::Pulse2, &champs);
    }
    let (a, maj) = b.palinc(Action::Redemarrer, &champs);
    assert_eq!(a.page, 5);
    champs.protocole = maj.protocole.unwrap();
    champs.remarque = maj.remarque.unwrap();
    assert_eq!(champs.remarque, "OK"); // 8 dans 7 à 11
    let (a, _) = b.palinc(Action::Protocoler, &champs);
    assert_eq!(a.page, 1);
    let log = std::fs::read(&b.protocole).unwrap();
    let texte: String = log.iter().map(|&o| o as char).collect();
    assert!(texte.contains("26-10-26,09:05:07 ,        9,  2,   7,  8,   <12, < 170,OK"), "{texte}");
    assert!(b.journal().contains(&format!("Protocole ajouté à {}.", b.protocole.display())));
}

#[test]
fn bus_debranche_pendant_l_assistant() {
    let b = banc(cotapi(20, 1), modules_de_test());
    b.connecter_modules();
    b.bus.debrancher();
    let r = b.service.executer(Operation::Palinc { action: Action::Lire, champs: Box::new(Champs { adresse: "0".into(), ..Champs::default() }) });
    assert!(r.unwrap_err().to_string().starts_with("Lecture module : erreur"));
    assert!(!b.service.etat().connecte);
}

#[test]
fn simulateur_muet_a_la_mauvaise_vitesse() {
    let b = banc(cotapi(20, 1), modules_de_test());
    b.connecter(Cible::Modules, 9600, "8N2").unwrap();
    match b.service.executer(Operation::ChercherModules).unwrap() {
        Resultat::Modules { lignes, .. } => assert!(lignes.is_empty()),
        r => panic!("{r:?}"),
    }
    let ports = b.service.lister_ports().unwrap();
    assert_eq!(ports[0].nom, PORT_SIMULE);
    assert!(b.service.etat().simulateur);
}

/// Message de l'assistant rendu en français (vide : aucun message).
fn texte_assistant(a: &flapflap_core::palinc::Assistant) -> String {
    a.message.as_ref().map(ToString::to_string).unwrap_or_default()
}
