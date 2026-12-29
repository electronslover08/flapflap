//! Bout en bout : `Liaison` contre le COTAP-I simulé, sur le port en mémoire
//! et l'horloge virtuelle. Reprend TestBoutEnBout et TestRTS de
//! test_fia_flapflap.py, qui sont sautés sous Windows (pas de pty) ; ceux-ci
//! tournent partout.

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use flapflap_core::cotapi::*;
use flapflap_core::horloge::{Horloge, HorlogeVirtuelle};
use flapflap_core::liaison::Liaison;
use flapflap_core::port::{Format, PiloteRts};
use flapflap_core::simulateur::cotapi::Cotapi;
use flapflap_core::simulateur::{Evenement, PortSimule, Temoin};
use flapflap_core::message::Message;
use flapflap_core::Journal;

struct Banc {
    lien: Liaison,
    sim: Temoin<Cotapi>,
    horloge: Arc<HorlogeVirtuelle>,
    journal: Arc<Mutex<Vec<String>>>,
}

fn banc_avec(cotapi: Cotapi, timeout_ms: u64, rts_emission: bool, verbeux: bool) -> Banc {
    let horloge = Arc::new(HorlogeVirtuelle::new());
    let format = Format::lire(9600, "7E1", "7E1 ou 8N1").unwrap();
    let port = PortSimule::new("COM9", cotapi, format, horloge.clone());
    let sim = port.temoin();
    let lignes = Arc::new(Mutex::new(Vec::new()));
    let copie = lignes.clone();
    let journal: Journal = Arc::new(move |m: Message| copie.lock().unwrap().push(m.to_string()));
    let lien = Liaison::new(
        Box::new(port),
        horloge.clone(),
        Duration::from_millis(timeout_ms),
        Arc::new(AtomicBool::new(verbeux)),
        journal,
        rts_emission,
    )
    .unwrap();
    Banc { lien, sim, horloge, journal: lignes }
}

fn banc(cotapi: Cotapi) -> Banc {
    banc_avec(cotapi, 500, false, false)
}

fn cotapi(adresse: u8, faces: usize) -> Cotapi {
    Cotapi::new(adresse, faces)
}

fn trame(adresse: u8, positions: [i32; 8]) -> Vec<u8> {
    message_affichage(adresse, &[&codes_face(&positions).unwrap()]).unwrap()
}

/// 14:32, Direct, Sion, Martigny, Lausanne -> « O" 20 7; ».
const DEPART_14_32: [i32; 8] = [14, 1, 39, 17, 15, 61, 22, 26];
/// 7:05, le reste neutre -> « HF      ».
const DEPART_7_05: [i32; 8] = [7, 35, 39, 61, 61, 61, 61, 61];

fn texte(q: &[&str], reps: &[String]) -> String {
    let q: Vec<String> = q.iter().map(|s| s.to_string()).collect();
    formater_reponses(&q, reps).iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
}

#[test]
fn afficher_avec_relecture() {
    let mut b = banc(cotapi(10, 2));
    let r = b.lien.questionner(10, "M2S0S1", ESSAIS_QUESTION).unwrap();
    b.lien.envoyer(&trame(10, DEPART_14_32)).unwrap();
    let sim = b.sim.appareil();
    // une face envoyée : la 2e ligne du contrôleur (2 faces) reste neutre
    assert_eq!(sim.affiche(), ["O\" 20 7;", "        "]);
    let corps: Vec<&[u8]> = sim.recus[..3].iter().map(|m| &m[5..]).collect();
    assert_eq!(corps, [&b"\x13M2\x04"[..], b"\x13S0\x04", b"\x13S1\x04"]);
    assert!(sim.recus[3].ends_with(b"\x02\x0cO\" 20 7;\x04"));
    // premier S0 après la mise sous tension : PF signalé
    assert!(texte(&["S0", "S1"], &r.reponses).contains("PF"));
    assert_eq!(sim.breaks, 0);
}

#[test]
fn envoi_seul_sans_question() {
    let mut b = banc(cotapi(20, 2));
    b.lien.envoyer(&trame(20, DEPART_7_05)).unwrap();
    let sim = b.sim.appareil();
    assert_eq!(sim.questions, 0);
    assert_eq!(sim.recus.len(), 1);
    assert_eq!(sim.affiche()[0], "HF      ");
    let mut ec = DEPART_7_05;
    ec[3] = 3; // EC = « $ »
    drop(sim);
    b.lien.envoyer(&trame(20, ec)).unwrap();
    assert_eq!(b.sim.appareil().affiche()[0], "HF $    ");
}

/// Régression (essais du 26.10.2026) : seul le 1er message après la mise sous
/// tension s'affichait. EOT ne remet pas le curseur au début ; ERP en tête de
/// chaque message le fait.
#[test]
fn affichages_successifs_grace_a_erp() {
    let mut b = banc(cotapi(20, 1));
    let mut vus = Vec::new();
    for (h, m) in [(7, 5), (14, 32), (9, 10)] {
        let mut pos = [39, 0, 39, 61, 61, 61, 61, 61];
        pos[0] = h;
        pos[1] = position_minute(m).unwrap();
        let face = codes_face(&pos).unwrap();
        b.lien.envoyer(&message_affichage(20, &[&face]).unwrap()).unwrap();
        assert_eq!(b.sim.appareil().affiche(), std::slice::from_ref(&face));
        vus.push(face);
    }
    assert_eq!(vus[..2], ["HF      ", "O\"      "]);
    // ancienne trame, sans ERP : le texte part dans la colonne fictive -> rien ne change
    b.lien.envoyer(b"\x01\x12020\x02HF      \x04").unwrap();
    assert_eq!(b.sim.appareil().affiche(), [vus[2].clone()]);
}

#[test]
fn module_absent_une_face() {
    let mut b = banc(cotapi(10, 1));
    b.lien.envoyer(&message_affichage(10, &["HF     @"]).unwrap()).unwrap();
    assert_eq!(b.sim.appareil().affiche(), ["HF     @"]);
}

#[test]
fn infos_en_relecture() {
    let mut b = banc(cotapi(10, 2));
    b.sim.appareil().definir_affichage(&["O\" 20 7;", "O\" 20 7;"]);
    let q = "M2S0S1S2S3S4R4R3R2R1";
    let r = b.lien.questionner(10, q, ESSAIS_QUESTION).unwrap();
    let qs = decouper_questions(q);
    let txt = formater_reponses(&qs, &r.reponses).iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
    assert!(txt.contains("« 46466666 »"), "{txt}");
    assert!(txt.contains("Lausanne"));
    assert!(txt.contains("pos 14 : 14."));
    assert!(txt.contains("pos 1 : 32"));
    assert!(!txt.contains("face"), "{txt}");
    assert_eq!(r.adresse.as_deref(), Some("010"));
}

#[test]
fn echo_de_l_adaptateur_ignore() {
    let mut c = cotapi(20, 2);
    c.echo = true;
    let mut b = banc_avec(c, 500, false, true);
    let r = b.lien.questionner(20, "M2S0S1S2S3S4R4R3R2R1", ESSAIS_QUESTION).unwrap();
    let txt = texte(&["S0", "S1", "S2", "S3", "S4", "R4", "R3", "R2", "R1"], &r.reponses);
    assert!(txt.contains("« 46466666 »"));
    assert!(txt.contains("S0 = 'B'"));
    assert!(b.journal.lock().unwrap().iter().any(|l| l.contains("écho de l'adaptateur ignoré")));
}

/// Réponses parfois incomplètes (26.10.2026) : chaque question part seule,
/// une réponse tronquée est redemandée.
#[test]
fn questions_une_par_message_avec_reprise() {
    let mut c = cotapi(20, 1);
    c.pertes = 2;
    c.definir_affichage(&["O\" 20 7;"]);
    let mut b = banc_avec(c, 300, false, false);
    let r = b.lien.questionner(20, "M2S0S1S2S3S4R4R3R2R1", ESSAIS_QUESTION).unwrap();
    assert_eq!(r.adresse.as_deref(), Some("020"));
    // S0 perdu 2 fois : le 1er S0 a déjà remis PF à zéro côté tableau (§3.3.3)
    assert_eq!(
        r.reponses,
        ["S0@", "S1@", "S2@", "S3@", "S4A", "46466666", "O\" 20 7;", "O\" 20 7;", "00000000"]
    );
    let sim = b.sim.appareil();
    assert_eq!(sim.questions, 12); // 1 message de commandes + 9 questions + 2 reprises
    assert_eq!(sim.recus[0], b"\x01\x12020\x13M2\x04");
    assert_eq!(sim.recus[1], b"\x01\x12020\x13S0\x04");
}

#[test]
fn question_sans_reponse_valide() {
    let mut c = cotapi(20, 1);
    c.pertes = 5;
    let mut b = banc_avec(c, 200, false, true);
    let r = b.lien.questionner(20, "S0S1", ESSAIS_QUESTION).unwrap();
    assert_eq!(r.reponses, ["", "S1@"]); // 3 essais ratés, puis réponse
    assert!(!r.brut.is_empty());
    assert!(texte(&["S0", "S1"], &r.reponses).contains("S0 : pas de réponse complète"));
    let j = b.journal.lock().unwrap();
    assert!(j.iter().any(|l| l.contains("(S0 : réponse absente ou incomplète") && l.contains("essai 3/3")));
}

/// 1re réponse R d'une longueur autre que 8 : acceptée seulement si une 2e
/// lecture donne la même chose (sinon un caractère perdu passerait).
#[test]
fn premiere_reponse_r_confirmee() {
    let mut c = cotapi(20, 1);
    c.pertes = 1;
    let mut b = banc_avec(c, 300, false, false);
    let r = b.lien.questionner(20, "R4R1", ESSAIS_QUESTION).unwrap();
    assert_eq!(r.reponses, ["46466666", "00000000"]); // « 4646666 » rejeté
}

#[test]
fn adresse_muette_un_seul_essai() {
    let mut b = banc_avec(cotapi(20, 2), 100, false, false);
    let t0 = b.horloge.maintenant();
    let r = b.lien.questionner(21, "S0S1R4", ESSAIS_QUESTION).unwrap();
    assert_eq!(r.reponses, ["", "", ""]);
    assert!(r.brut.is_empty());
    // une seule attente par question, pas 3 x 3 essais
    assert!(b.horloge.maintenant() - t0 < Duration::from_millis(800));
    assert_eq!(b.sim.appareil().questions, 0);
}

#[test]
fn reinitialisation_par_break() {
    let mut b = banc(cotapi(20, 2));
    b.lien.questionner(20, "S0", 1).unwrap(); // PF remis à zéro
    let t0 = b.horloge.maintenant();
    b.lien.envoyer_break(DELAI_APRES_BREAK).unwrap();
    assert!(b.horloge.maintenant() - t0 >= Duration::from_millis(250) + DELAI_APRES_BREAK);
    assert_eq!(b.sim.appareil().breaks, 1);
    let ev: Vec<Evenement> = b.sim.evenements().into_iter().map(|e| e.1).collect();
    assert!(ev.contains(&Evenement::Break(true)) && ev.contains(&Evenement::Break(false)));
    let r = b.lien.questionner(20, "S0", 1).unwrap();
    assert_eq!(r.reponses, ["S0B"]); // redémarrage signalé
}

#[test]
fn mode_test_signale_et_texte_ignore() {
    let mut c = cotapi(10, 2);
    c.test_local = true;
    let mut b = banc(c);
    let r = b.lien.questionner(10, "M2S0S1", ESSAIS_QUESTION).unwrap();
    b.lien.envoyer(&trame(10, DEPART_7_05)).unwrap();
    let q: Vec<String> = ["S0", "S1"].iter().map(|s| s.to_string()).collect();
    let alertes = alertes_etat(&q, &r.reponses).iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
    assert!(alertes.contains("interrupteur vers le BAS"), "{alertes}");
    assert_eq!(b.sim.appareil().affiche(), ["        ", "        "]);
}

#[test]
fn mauvaise_adresse_pas_de_reponse() {
    let mut b = banc(cotapi(10, 2));
    let r = b.lien.questionner(11, "M2S0S1S2S3S4R4R3R2R1", ESSAIS_QUESTION).unwrap();
    assert!(r.brut.is_empty());
    assert!(r.reponses.iter().all(String::is_empty));
}

/// Recherche de l'adresse : S0 sur chaque adresse, délai court. Horloge
/// virtuelle : les 256 adresses en quelques millisecondes réelles.
#[test]
fn recherche_des_256_adresses() {
    let mut b = banc_avec(cotapi(21, 2), 150, false, false);
    let debut_reel = Instant::now();
    let t0 = b.horloge.maintenant();
    let trouves: Vec<u8> = (0..=255u8)
        .filter(|&a| {
            let r = b.lien.questionner(a, "S0", ESSAIS_QUESTION).unwrap();
            !r.reponses[0].is_empty()
        })
        .collect();
    assert_eq!(trouves, [21]);
    let virtuel = b.horloge.maintenant() - t0;
    // 255 adresses muettes x ~0,15 s : ~40 s sur le vrai tableau (Python : ~45 s)
    assert!(virtuel > Duration::from_secs(35) && virtuel < Duration::from_secs(50), "{virtuel:?}");
    assert!(debut_reel.elapsed() < Duration::from_secs(2));
}

#[test]
fn journal_detaille_des_octets() {
    let mut b = banc_avec(cotapi(20, 1), 300, false, true);
    b.lien.questionner(20, "S0", 1).unwrap();
    let j = b.journal.lock().unwrap();
    assert!(j.contains(&"  -> <SOH><DC2>020<DC3>S0<EOT>".to_owned()));
    assert!(j.contains(&"     01 12 30 32 30 13 53 30 04".to_owned()));
    assert!(j.iter().any(|l| l.starts_with("  <- <SOH><DC2>020<STX>S0B<EOT>")));
}

#[test]
fn adaptateur_debranche() {
    let mut b = banc(cotapi(20, 1));
    b.sim.debrancher();
    let e = b.lien.envoyer(&trame(20, DEPART_7_05)).unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::NotConnected);
}

// ------------------------------------------------------------------- RTS
fn port_rts(bauds: u32, format: &str) -> (PortSimule<Cotapi>, Arc<HorlogeVirtuelle>) {
    let horloge = Arc::new(HorlogeVirtuelle::new());
    let f = Format::lire(bauds, format, "").unwrap();
    (PortSimule::new("COM9", cotapi(20, 1), f, horloge.clone()), horloge)
}

#[test]
fn rts_leve_seulement_pendant_l_emission() {
    let (mut port, horloge) = port_rts(9600, "7E1");
    let temoin = port.temoin();
    let pilote = PiloteRts::installer(&mut port, true, FIFO_EMISSION, None);
    pilote.emettre(&mut port, &*horloge, |p| p.ecrire(b"abc")).unwrap();
    let ev = temoin.evenements();
    let noms: Vec<&Evenement> = ev.iter().map(|e| &e.1).collect();
    assert_eq!(
        noms,
        [
            &Evenement::Dtr(true),
            &Evenement::Rts(false), // repos : RTS bas
            &Evenement::Rts(true),
            &Evenement::Ecriture(b"abc".to_vec()),
            &Evenement::EmissionFinie,
            &Evenement::Rts(false),
        ]
    );
    let car = Duration::from_secs_f64(10.0 / 9600.0);
    assert_eq!(ev[4].0 - ev[3].0, car * 3); // 3 caractères sur la ligne
    // RTS rabaissé 16 caractères après la fin de l'émission (FIFO de l'UART)
    assert_eq!(ev[5].0 - ev[4].0, car * 16);
}

#[test]
fn rts_fixe() {
    let (mut port, horloge) = port_rts(9600, "7E1");
    let temoin = port.temoin();
    let pilote = PiloteRts::installer(&mut port, false, FIFO_EMISSION, None);
    pilote.emettre(&mut port, &*horloge, |p| p.ecrire(b"x")).unwrap();
    let rts: Vec<bool> = temoin
        .evenements()
        .into_iter()
        .filter_map(|e| if let Evenement::Rts(v) = e.1 { Some(v) } else { None })
        .collect();
    assert_eq!(rts, [true]);
}

#[test]
fn rts_court_pour_le_bus_des_modules() {
    let (mut port, horloge) = port_rts(19200, "8N2");
    let temoin = port.temoin();
    let pilote = PiloteRts::installer(&mut port, true, 2, None);
    pilote.emettre(&mut port, &*horloge, |p| p.ecrire(b"\xff\xd0\x03")).unwrap();
    let ev = temoin.evenements();
    let fin = ev.iter().find(|e| e.1 == Evenement::EmissionFinie).unwrap().0;
    // 2 x 0,57 ms << 16 caractères
    assert_eq!(ev.last().unwrap().0 - fin, Duration::from_secs_f64(11.0 / 19200.0) * 2);
}

#[test]
fn rts_pilote_pendant_un_echange_complet() {
    let mut b = banc_avec(cotapi(20, 1), 300, true, false);
    b.lien.questionner(20, "S0", 1).unwrap();
    let rts: Vec<bool> = b
        .sim
        .evenements()
        .into_iter()
        .filter_map(|e| if let Evenement::Rts(v) = e.1 { Some(v) } else { None })
        .collect();
    assert_eq!(rts, [false, true, false]);
}
