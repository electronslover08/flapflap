//! « Comme en gare » sans réseau : réponses enregistrées de l'API
//! (`app/donnees-test/horaire/`, provenance dans son LISEZMOI.md), heure donnée
//! par le test, tableau de Sierre et tableaux inventés.

mod fictif;

use fictif::{hautepierre, lire, valbourg};
use flapflap_core::horaire::*;
use flapflap_core::message::Message;
use flapflap_core::msg;
use flapflap_core::panneau::{charger_dossier, Panneau, PaletteVisee};
use serde_json::{json, Value};
use std::sync::Arc;

const SIERRE_API: u32 = 8501509;
const MINUTE: i64 = 60;

fn reponse(nom: &str) -> Vec<u8> {
    let chemin = format!("{}/../../donnees-test/horaire/{nom}.json", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&chemin).unwrap_or_else(|e| panic!("{chemin} : {e}"))
}

/// Heure suisse de décembre 2026 (UTC + 1) ; jour 32 = 1er janvier.
fn le(jour: i64, heure: i64, minute: i64) -> i64 {
    const LE_28_A_22H28: i64 = 1_798_493_280;
    LE_28_A_22H28 + (jour - 28) * 86_400 + (heure - 22) * 3600 + (minute - 28) * MINUTE
}

/// Le 28.12.2026, soir des réponses de Sierre.
fn a(heure: i64, minute: i64) -> i64 {
    le(28, heure, minute)
}

fn panne() -> Message {
    msg!("gare.erreur.http", code = 503)
}

/// Un suivi à qui on répond à la main.
struct Banc {
    suivi: Suivi,
    nouvelles: Vec<Nouvelle>,
}

impl Banc {
    fn new(id_api: u32, voie: &str, bini: bool, maintenant: i64) -> Banc {
        Banc { suivi: Suivi::new(id_api, voie, bini, maintenant), nouvelles: Vec::new() }
    }

    /// Suivi de Sierre voie 3, sans BINI, avec une première réponse.
    fn sierre(maintenant: i64, departs: &str) -> Banc {
        let mut b = Banc::new(SIERRE_API, "3", false, maintenant);
        b.departs(maintenant, &reponse(departs));
        b
    }

    fn demander(&mut self, maintenant: i64) -> Demande {
        self.suivi.demande(maintenant).unwrap_or_else(|| panic!("aucune requête à {maintenant}"))
    }

    fn departs(&mut self, maintenant: i64, corps: &[u8]) {
        assert!(matches!(self.demander(maintenant), Demande::Departs { .. }));
        let n = self.suivi.recevoir(maintenant, Ok(corps));
        self.nouvelles.push(n);
    }

    fn arrivees(&mut self, maintenant: i64, corps: &[u8]) {
        assert!(matches!(self.demander(maintenant), Demande::Arrivees { .. }));
        assert_eq!(self.suivi.recevoir(maintenant, Ok(corps)), Nouvelle::Rien);
    }

    fn echec(&mut self, maintenant: i64) {
        self.demander(maintenant);
        let n = self.suivi.recevoir(maintenant, Err(panne()));
        self.nouvelles.push(n);
    }

    fn vue(&mut self, maintenant: i64) -> (PhaseGare, Cible, Option<String>, Option<String>) {
        let v = self.suivi.vue(maintenant);
        (v.phase, v.cible, v.entree.map(|e| format!("{} {}", e.train.nom(), TrainGare::from(&e).heure)), v.message.map(|m| m.cle))
    }

    fn train(&mut self, maintenant: i64) -> TrainGare {
        TrainGare::from(&self.entree(maintenant))
    }

    fn entree(&mut self, maintenant: i64) -> Entree {
        let v = self.suivi.vue(maintenant);
        v.entree.unwrap_or_else(|| panic!("aucun train : {:?}", v.phase))
    }

    fn composer(&mut self, maintenant: i64, p: &Panneau) -> Composee {
        let e = self.entree(maintenant);
        composer(p, &e.train, self.suivi.voie(), self.suivi.destination_passee(&e.train))
    }
}

fn train(phase: PhaseGare, cible: Cible, nom: &str) -> (PhaseGare, Cible, Option<String>, Option<String>) {
    (phase, cible, Some(nom.into()), None)
}

fn en_train(nom: &str) -> (PhaseGare, Cible, Option<String>, Option<String>) {
    train(PhaseGare::Train, Cible::Train, nom)
}

fn en_bini(nom: &str) -> (PhaseGare, Cible, Option<String>, Option<String>) {
    train(PhaseGare::Terminus, Cible::Bini, nom)
}

/// Un départ inventé : heure de Valbourg, arrêts, destination = dernier arrêt.
fn depart(ligne: (&str, &str), arrets: &[&str]) -> Train {
    let prevu = a(22, 28);
    Train {
        numero: "000001".into(),
        categorie: ligne.0.into(),
        ligne: (!ligne.1.is_empty()).then(|| ligne.1.into()),
        destination: arrets.last().copied().unwrap_or_default().into(),
        prevu,
        heure: (22, 28),
        reel: prevu,
        retard: None,
        voie: "1".into(),
        voie_prevue: None,
        supprime: false,
        arrets: arrets.iter().map(|&x| x.into()).collect(),
        parcours: None,
    }
}

fn textes(p: &Panneau, c: &Composee) -> String {
    p.textes(&c.positions).to_string()
}

fn manques(c: &Composee) -> Vec<String> {
    c.manques.iter().map(ToString::to_string).collect()
}

fn visees(liste: &[(&str, usize)]) -> Vec<PaletteVisee> {
    liste.iter().map(|&(m, position)| PaletteVisee { module: m.into(), position }).collect()
}

// ------------------------------------------------------------------ Sierre
/// Critère d'acceptation du cahier des charges.
#[test]
fn ir_95_de_22h28_vers_geneve() {
    let sierre = Panneau::sierre();
    let mut b = Banc::sierre(a(22, 23), "sierre_ir95_2228");
    let c = b.composer(a(22, 23), sierre);
    //                       heure min ret cat via1 rem via2 dest
    assert_eq!(c.positions, [22, 58, 39, 19, 15, 61, 8, 13]);
    assert_eq!(textes(sierre, &c), "22., 28, IR, Sion, Lausanne, Genève");
    assert_eq!((c.manques, c.obsoletes), (vec![], vec![]));
    let t = b.train(a(22, 23));
    let attendu = json!({
        "nom": "IR 95", "destination": "Genève", "heure": "22:28", "retard": null, "voie": "3",
        "voie_prevue": null, "supprime": false, "terminus": false,
    });
    assert_eq!(serde_json::to_value(&t).unwrap(), attendu);
}

/// Toute la soirée de la voie 3 : chaque train jusqu'à la fin de sa minute.
#[test]
fn les_trains_se_suivent_sans_nouvelle_reponse() {
    let mut b = Banc::sierre(a(22, 23), "sierre_ir95_2228");
    assert_eq!(b.vue(a(22, 28) + 59), en_train("IR 95 22:28"));
    assert_eq!(b.vue(a(22, 29)), en_train("IR 90 22:51"));
    assert_eq!(b.vue(a(22, 52)), en_train("R 91 23:08"));
    let c = b.composer(a(22, 52), Panneau::sierre());
    assert_eq!(c.positions[3], 29, "R Regio, et non Regio (obsolète, avec l'œil)");
    assert_eq!(textes(Panneau::sierre(), &c), "23., 08, R Regio, St-Léonard, St-Maurice, Monthey");
}

#[test]
fn retard_dans_son_module_et_heure_prevue() {
    let mut b = Banc::sierre(a(22, 23), "sierre_retard_25min_modifie");
    let c = b.composer(a(22, 23), Panneau::sierre());
    // IR 95 réel à 22:53 : l'IR 90 de 22:51 passe devant
    assert_eq!(textes(Panneau::sierre(), &c), "22., 51, IR 90, Sion, Vevey, Lausanne");
    let c = b.composer(a(22, 52), Panneau::sierre());
    assert_eq!(textes(Panneau::sierre(), &c), "22., 28, env. 25 minutes plus tard, IR, Sion, Lausanne, Genève");
    assert_eq!(c.positions[2], 21);
    assert_eq!(b.train(a(22, 52)).retard, Some(25));
    assert_eq!(b.vue(a(22, 53) + 59), en_train("IR 95 22:28"), "encore à quai 25 minutes après l'heure prévue");
    assert_eq!(b.vue(a(22, 54)), en_train("R 91 23:08"));
}

/// À l'heure et sans temps réel : même tableau, information différente.
#[test]
fn a_l_heure_n_est_pas_sans_temps_reel() {
    let mut heure = Banc::sierre(a(22, 23), "sierre_a_l_heure_modifie");
    let mut inconnu = Banc::sierre(a(22, 23), "sierre_ir95_2228");
    let sierre = Panneau::sierre();
    assert_eq!(heure.composer(a(22, 23), sierre), inconnu.composer(a(22, 23), sierre));
    assert_eq!((heure.train(a(22, 23)).retard, inconnu.train(a(22, 23)).retard), (Some(0), None));
}

#[test]
fn palette_de_retard_la_plus_proche() {
    let sierre = Panneau::sierre();
    let position = |minutes: i64| {
        let mut t = depart(("IR", "95"), &["Genève"]);
        t.retard = Some(minutes);
        composer(sierre, &t, "3", false).positions[2]
    };
    // imprimées : 1 à 20, 25 à 60 de 5 en 5, 90 ; montrées à partir de 3
    let attendus = [(-2, 39), (0, 39), (1, 39), (2, 39), (3, 3), (4, 4), (20, 20), (22, 20), (23, 21), (57, 27), (58, 28), (60, 28), (75, 28), (76, 29), (90, 29), (240, 29)];
    for (minutes, palette) in attendus {
        assert_eq!(position(minutes), palette, "{minutes} min");
    }
}

#[test]
fn suppression() {
    let mut b = Banc::sierre(a(22, 23), "sierre_suppression_modifie");
    let c = b.composer(a(22, 23), Panneau::sierre());
    assert_eq!(c.positions, [22, 58, 30, 19, 15, 61, 8, 13]);
    assert!(b.train(a(22, 23)).supprime);
    assert_eq!(b.vue(a(22, 29)), en_train("IR 90 22:51"), "un train supprimé quitte aussi la file");
    // une vraie, à Zürich, le 27.12.2026
    let mut b = Banc::new(8503000, "11", false, le(27, 22, 37));
    b.departs(le(27, 22, 37), &reponse("zuerich_suppression"));
    let t = b.train(le(27, 22, 37));
    assert_eq!((t.nom.as_str(), t.supprime, t.retard), ("IR 13", true, None));
}

/// Un train qui change de voie quitte l'ancienne et entre dans la nouvelle, où
/// la remarque « départ voie 2 », obsolète mais exacte, est la seule.
#[test]
fn changement_de_voie() {
    let mut b = Banc::sierre(a(22, 23), "sierre_changement_voie_modifie");
    assert_eq!(b.vue(a(22, 23)), en_train("IR 90 22:51"));

    let mut b = Banc::new(SIERRE_API, "2", false, a(22, 23));
    b.departs(a(22, 23), &reponse("sierre_changement_voie_modifie"));
    let t = b.train(a(22, 23));
    assert_eq!((t.nom.as_str(), t.voie.as_str(), t.voie_prevue.as_deref()), ("IR 95", "2", Some("3")));
    let c = b.composer(a(22, 23), Panneau::sierre());
    assert_eq!(textes(Panneau::sierre(), &c), "22., 28, IR, Sion, départ voie 2, Lausanne, Genève");
    assert_eq!((c.obsoletes, c.manques), (visees(&[("remarque", 19)]), vec![]));
    // sans palette pour le dire : pas un manque, le reste du tableau est juste
    let mut t = b.entree(a(22, 23)).train;
    t.voie = "7".into();
    assert_eq!(composer(Panneau::sierre(), &t, "7", false).positions[5], 61);
    // une autre partie de la même voie n'est pas un changement
    let mut v: Value = serde_json::from_slice(&reponse("sierre_changement_voie_modifie")).unwrap();
    v["stationboard"][1]["stop"]["prognosis"]["platform"] = json!("3A");
    let mut b = Banc::new(SIERRE_API, "3", false, a(22, 23));
    b.departs(a(22, 23), v.to_string().as_bytes());
    assert_eq!((b.train(a(22, 23)).voie, b.train(a(22, 23)).voie_prevue), ("3A".into(), None));
}

#[test]
fn passage_de_minuit() {
    let sierre = Panneau::sierre();
    let mut b = Banc::sierre(a(23, 9), "sierre_ir95_2228");
    assert_eq!(b.vue(a(23, 9)), en_train("R 91 00:08"));
    let c = b.composer(a(23, 9), sierre);
    assert_eq!((c.positions[0], c.positions[1]), (0, 38));
    assert_eq!(b.vue(le(29, 0, 8)), en_train("R 91 00:08"));
    assert_eq!(b.vue(le(29, 0, 9)).0, PhaseGare::AucunTrain);

    // vraie soirée : dernier train de la nuit, puis le premier du matin
    let mut b = Banc::sierre(le(27, 22, 32), "sierre_soir_temps_reel");
    assert_eq!(b.vue(le(28, 0, 9)), en_train("R 91 00:08"), "une minute de retard");
    let c = b.composer(le(28, 0, 10), sierre);
    assert_eq!(manques(&c), ["Destination : pas de palette « Martigny », module au bleu."]);
    assert_eq!(c.positions[7], 61);
    let c = b.composer(le(28, 1, 2), sierre);
    assert_eq!(textes(sierre, &c), "4., 46, IR 90, Sion Lausanne, Genève, Genève Aéroport");
}

#[test]
fn aucun_train_sur_la_voie() {
    let mut b = Banc::sierre(a(22, 23), "sierre_voie_3_sans_train_modifie");
    let v = b.suivi.vue(a(22, 23));
    assert_eq!((v.phase, v.cible, v.entree), (PhaseGare::AucunTrain, Cible::Bleu, None));
    assert_eq!(v.message.unwrap().to_string(), "Aucun train annoncé voie 3 avant 00:38.");
    let mut b = Banc::sierre(a(22, 23), "sierre_aucun_depart");
    let v = b.suivi.vue(a(22, 23));
    assert_eq!((v.cible, v.message.unwrap().to_string()), (Cible::Bleu, "Aucun train annoncé voie 3.".into()));
}

/// Deux trains de la même minute changent de place d'une réponse à l'autre.
#[test]
fn l_ordre_de_la_reponse_ne_compte_pas() {
    let deroule = |departs: &Value, arrivees: &Value| {
        let mut b = Banc::new(SIERRE_API, "3", true, a(22, 23));
        b.departs(a(22, 23), departs.to_string().as_bytes());
        b.arrivees(a(22, 23) + 2, arrivees.to_string().as_bytes());
        (0..130)
            .map(|m| {
                let t = a(22, 24) + m * MINUTE;
                (b.vue(t), b.suivi.vue(t).entree.map(|e| composer(Panneau::sierre(), &e.train, "3", false)))
            })
            .collect::<Vec<_>>()
    };
    let mut d: Value = serde_json::from_slice(&reponse("departs_sierre_terminus_voie_3_modifie")).unwrap();
    // un second train à la même minute, sur la même voie
    let mut jumeau = d["stationboard"][3].clone();
    (jumeau["name"], jumeau["number"], jumeau["to"]) = (json!("001739"), json!("90"), json!("Lausanne"));
    d["stationboard"].as_array_mut().unwrap().push(jumeau);
    let r: Value = serde_json::from_slice(&reponse("arrivees_sierre_terminus_voie_3_modifie")).unwrap();
    let attendu = deroule(&d, &r);
    assert_eq!(attendu[0].0, en_train("IR 95 22:28"), "à la même minute, le plus petit numéro de train");
    for n in 1..d["stationboard"].as_array().unwrap().len() {
        for x in [&mut d, &mut r.clone()] {
            let trains = x["stationboard"].as_array_mut().unwrap();
            let n = n % trains.len();
            trains.rotate_left(n);
            trains.reverse();
        }
        let mut r = r.clone();
        r["stationboard"].as_array_mut().unwrap().reverse();
        assert_eq!(deroule(&d, &r), attendu);
    }
}

// ------------------------------------------------------------------ réponses fausses et pannes
#[test]
fn reponse_illisible_ou_tronquee() {
    let bonne = reponse("sierre_ir95_2228");
    let mut mauvaises: Vec<Vec<u8>> = [0, 1, 100, 4000, bonne.len() - 3].map(|n| bonne[..n].to_vec()).into();
    mauvaises.extend([b"<html>503</html>".to_vec(), b"Invalid value for Parameter `limit`.".to_vec(), b"{}".to_vec(), b"null".to_vec(), vec![0xFF, 0xFE]]);
    mauvaises.push(br#"{"errors":[{"message":"x"}]}"#.to_vec());
    for corps in mauvaises {
        match analyser(&corps, SIERRE_API) {
            Err(Panne::Passagere(m)) => assert_eq!(m.cle, "gare.erreur.reponse"),
            r => panic!("{} octets : {r:?}", corps.len()),
        }
        // pendant le suivi : une panne comme une autre, l'affichage reste
        let mut b = Banc::sierre(a(22, 23), "sierre_ir95_2228");
        b.departs(a(22, 24), &corps);
        assert!(matches!(&b.nouvelles[1], Nouvelle::HorsLigne(m) if m.cle == "gare.erreur.reponse"));
        assert_eq!(b.vue(a(22, 24)), (PhaseGare::HorsLigne, Cible::Train, Some("IR 95 22:28".into()), Some("gare.hors_ligne".into())));
    }
}

/// `id` inconnu, ou pris pour un nom : code 200, mais pas notre gare.
#[test]
fn gare_inconnue_de_l_horaire() {
    for nom in ["erreur_id_inconnu_http200", "erreur_id_texte_http200_autre_gare"] {
        assert_eq!(analyser(&reponse(nom), SIERRE_API), Err(Panne::GareInconnue), "{nom}");
        let mut b = Banc::sierre(a(22, 23), nom);
        assert_eq!(b.nouvelles, [Nouvelle::GareInconnue]);
        // après des réponses valables, c'est une panne passagère
        let mut b2 = Banc::sierre(a(22, 23), "sierre_ir95_2228");
        b2.departs(a(22, 24), &reponse(nom));
        assert_eq!(b2.nouvelles[1], Nouvelle::HorsLigne(msg!("gare.erreur.sans_api")));
        assert_eq!(b.vue(a(22, 24)).1, Cible::Attendre);
    }
    assert!(analyser(&reponse("sierre_ir95_2228"), 8501506).is_err());
}

/// Une valeur absente ou nulle n'empêche pas de lire les autres trains.
#[test]
fn train_incomplet() {
    let mut v: Value = serde_json::from_slice(&reponse("sierre_ir95_2228")).unwrap();
    v["stationboard"][0] = json!({ "stop": { "departure": null } });
    v["stationboard"][2] = json!({ "stop": { "departure": "bientôt" }, "to": null, "passList": null });
    let mut b = Banc::new(SIERRE_API, "3", false, a(22, 23));
    b.departs(a(22, 23), v.to_string().as_bytes());
    assert_eq!(b.vue(a(22, 23)), en_train("IR 95 22:28"));
    // sans voie ni destination : jamais supposées
    v["stationboard"][1]["stop"]["platform"] = Value::Null;
    v["stationboard"][3]["to"] = Value::Null;
    let mut b = Banc::new(SIERRE_API, "3", false, a(22, 23));
    b.departs(a(22, 23), v.to_string().as_bytes());
    assert_eq!(b.vue(a(22, 23)), en_train("IR 90 22:51"));
    assert_eq!(b.composer(a(22, 23), Panneau::sierre()).positions[7], 61);
}

/// Panne : affichage gardé jusqu'au départ du train, bleu ensuite, essais de
/// plus en plus espacés, puis reprise toute seule.
#[test]
fn panne_puis_reprise() {
    let mut b = Banc::sierre(a(22, 23), "sierre_ir95_2228");
    let (mut t, mut essais) = (a(22, 24), Vec::new());
    for _ in 0..6 {
        assert_eq!(b.suivi.demande(t - 1), None, "pas avant l'échéance");
        b.echec(t);
        let suivante = b.suivi.dates().1;
        essais.push((suivante - t) / MINUTE);
        t = suivante;
    }
    assert_eq!(essais, [1, 2, 4, 5, 5, 5]);
    assert_eq!(b.nouvelles[1..], [Nouvelle::HorsLigne(panne()), Nouvelle::Rien, Nouvelle::Rien, Nouvelle::Rien, Nouvelle::Rien, Nouvelle::Rien]);

    let hors_ligne = |cible, nom: Option<&str>, cle: &str| (PhaseGare::HorsLigne, cible, nom.map(String::from), Some(cle.to_owned()));
    assert_eq!(b.vue(a(22, 28) + 59), hors_ligne(Cible::Train, Some("IR 95 22:28"), "gare.hors_ligne"));
    // l'IR 90 de 22:51 est connu, mais plus personne ne dit s'il a du retard
    assert_eq!(b.vue(a(22, 29)), hors_ligne(Cible::Bleu, None, "gare.hors_ligne_bleu"));
    assert_eq!(b.suivi.dates().0, Some(a(22, 23)), "dernière réponse valable");

    b.departs(t, &reponse("sierre_ir95_2228"));
    assert_eq!(b.nouvelles.last(), Some(&Nouvelle::Reprise));
    assert_eq!(b.vue(t), en_train("IR 90 22:51"));
    assert_eq!(b.suivi.dates().1, t + MINUTE, "rythme normal");
}

#[test]
fn api_muette_des_le_depart() {
    let mut b = Banc::new(SIERRE_API, "3", true, a(22, 23));
    assert_eq!(b.vue(a(22, 23)), (PhaseGare::Chargement, Cible::Attendre, None, None));
    b.echec(a(22, 23) + 15);
    // rien de connu : le tableau garde ce qu'il montrait
    assert_eq!(b.vue(a(22, 40)), (PhaseGare::HorsLigne, Cible::Attendre, None, Some("gare.erreur.http".into())));
    b.departs(a(22, 40), &reponse("sierre_ir95_2228"));
    assert_eq!(b.vue(a(22, 40)).0, PhaseGare::Chargement, "arrivées pas encore lues");
    b.echec(a(22, 40) + 2);
    assert_eq!(b.vue(a(22, 40) + 2), en_train("IR 90 22:51"), "sans arrivées, les départs restent justes");
}

/// Après une longue panne ou une mise en veille, la fenêtre s'élargit.
#[test]
fn longue_interruption() {
    let mut b = Banc::sierre(a(18, 0), "sierre_ir95_2228");
    assert_eq!(b.demander(a(22, 23)), Demande::Departs { depuis: a(20, 23), limite: 300 });
}

// ------------------------------------------------------------------ requêtes
#[test]
fn parametres_des_requetes() {
    let d = Demande::Departs { depuis: a(22, 23) + 40, limite: 100 };
    let p = d.parametres(SIERRE_API);
    let valeur = |nom: &str| p.iter().filter(|(n, _)| *n == nom).map(|(_, v)| v.as_str()).collect::<Vec<_>>();
    assert_eq!(d.chemin(), "stationboard");
    assert_eq!(valeur("id"), ["8501509"]);
    assert_eq!(valeur("limit"), ["100"]);
    assert_eq!(valeur("datetime"), ["2026-12-28 22:23"], "heure suisse, à la minute");
    assert_eq!((valeur("transportations[]"), valeur("showCancelled")), (vec!["train"], vec!["1"]));
    assert!(valeur("type").is_empty() && valeur("fields[]").contains(&"stationboard/stop/prognosis/platform"));
    let r = Demande::Arrivees { depuis: 0, limite: 200 }.parametres(1);
    assert!(r.contains(&("type", "arrival".into())) && r.contains(&("datetime", "1970-01-01 01:00".into())));
}

/// `datetime` remonte au plus ancien train pas encore parti : sans cela, l'API
/// l'oublie dès son heure prévue (vu à Olten, IC 1 de 23:00).
#[test]
fn train_en_retard_encore_a_quai() {
    let t = le(27, 23, 1) + 30;
    let ic1 = |nom: &str| {
        let mut b = Banc::new(8500218, "7", false, t);
        b.departs(t, &reponse(nom));
        b
    };
    let mut sans = ic1("olten_retard_apres_heure_sans_datetime");
    assert_eq!(sans.vue(t).0, PhaseGare::AucunTrain, "le piège : l'IC 1 a disparu de la réponse");
    let mut b = ic1("olten_retard_apres_heure_avec_datetime");
    assert_eq!((b.vue(t), b.train(t).retard), (en_train("IC 1 23:00"), Some(11)));
    // première requête : deux heures en arrière ; ensuite, un quart d'heure
    let mut neuf = Banc::new(8500218, "7", false, t);
    assert_eq!(neuf.demander(t), Demande::Departs { depuis: t - 120 * MINUTE, limite: 300 });
    assert!(matches!(b.demander(t + 60), Demande::Departs { depuis, .. } if depuis == t + 60 - RECUL_MIN), "23:00 est dedans");
    b.suivi.recevoir(t + 61, Ok(&reponse("olten_retard_apres_heure_avec_datetime")));
    assert_eq!(b.vue(le(27, 23, 11) + 59), en_train("IC 1 23:00"));
    assert_eq!(b.vue(le(27, 23, 12)).0, PhaseGare::AucunTrain);

    // plus de 15 minutes : l'heure prévue du train ; ceux du recul s'ajoutent aux 100
    let mut b = Banc::sierre(a(22, 23), "sierre_retard_25min_modifie");
    b.vue(a(22, 23));
    b.departs(a(22, 40), &reponse("sierre_retard_25min_modifie"));
    assert_eq!(b.demander(a(22, 44)), Demande::Departs { depuis: a(22, 28), limite: 101 });
}

/// Une minute au moins entre deux lectures des départs, arrivées entre les deux.
#[test]
fn rythme() {
    let debut = a(12, 0);
    let mut b = Banc::new(SIERRE_API, "3", true, debut);
    let (departs, arrivees) = (reponse("departs_sierre_terminus_voie_3_modifie"), reponse("arrivees_sierre_terminus_voie_3_modifie"));
    let mut heures = (Vec::new(), Vec::new());
    for t in debut..debut + 3600 {
        if let Some(d) = b.suivi.demande(t) {
            assert_eq!(b.suivi.demande(t), None, "une seule requête à la fois");
            match d {
                Demande::Departs { .. } => {
                    heures.0.push(t - debut);
                    b.suivi.recevoir(t, Ok(&departs));
                }
                Demande::Arrivees { .. } => {
                    heures.1.push(t - debut);
                    b.suivi.recevoir(t, Ok(&arrivees));
                }
                Demande::Parcours(p) => panic!("{p:?}"),
            }
            b.suivi.vue(t);
        }
    }
    assert_eq!(heures.0, (0..60).map(|m| m * 60).collect::<Vec<_>>());
    assert_eq!(heures.1[..3], [2, 630, 1230]);
    assert_eq!(heures.1.len(), 6, "toutes les 10 minutes");
    // sans BINI, jamais d'arrivées
    let mut b = Banc::sierre(debut, "sierre_ir95_2228");
    for t in debut + 1..debut + 1200 {
        match b.suivi.demande(t) {
            Some(Demande::Departs { .. }) => drop(b.suivi.recevoir(t, Ok(&departs))),
            Some(d) => panic!("{d:?}"),
            None => {}
        }
    }
}

/// Arrêter puis relancer dans la minute : la dernière réponse sert encore.
#[test]
fn relance_sans_nouvelle_requete() {
    let mut b = Banc::sierre(a(22, 23), "sierre_ir95_2228");
    b.vue(a(22, 23));
    let mut s = b.suivi.clone().reprendre(SIERRE_API, "2", false, a(22, 23) + 20);
    let v = s.vue(a(22, 23) + 20);
    assert_eq!(v.entree.unwrap().train.nom(), "IR 95", "voie 2, 22:31");
    assert_eq!(s.demande(a(22, 23) + 59), None);
    assert_eq!(s.demande(a(22, 24)), Some(Demande::Departs { depuis: a(20, 24), limite: 300 }), "tout est relu pour l'autre voie");
    // plus tard, ou pour une autre gare : on repart de rien
    let mut s = b.suivi.clone().reprendre(SIERRE_API, "3", false, a(22, 24));
    assert_eq!(s.vue(a(22, 24)).phase, PhaseGare::Chargement);
    assert!(s.demande(a(22, 24)).is_some());
    let mut s = b.suivi.clone().reprendre(8500218, "3", false, a(22, 23) + 20);
    assert!(s.vue(a(22, 23) + 20).phase == PhaseGare::Chargement && s.demande(a(22, 23) + 20).is_some());
}

/// L'horloge du PC est remise à l'heure pendant le suivi, comme l'avertissement
/// le demande : il ne reste pas bloqué jusqu'à l'ancienne échéance.
#[test]
fn horloge_du_pc_reculee() {
    let sierre = || Banc::sierre(a(22, 23), "sierre_ir95_2228").suivi;
    assert!(sierre().demande(a(18, 0)).is_some());
    assert!(sierre().demande(a(22, 21)).is_some(), "deux minutes de moins");
    // quelques secondes (réglage automatique) : pas de requête de plus
    assert_eq!(sierre().demande(a(22, 23) - 20), None);
}

/// En-tête `Date` des réponses.
#[test]
fn date_du_serveur() {
    assert_eq!(lire_date("Mon, 28 Dec 2026 21:28:00 GMT"), Some(a(22, 28)));
    for t in ["", "Mon, 28 Dec 2026 21:28:00", "Mon, 28 Déc 2026 21:28:00 GMT", "Mon, 28 Dec 2026 21:28 GMT", "2026-12-28T21:28:00Z"] {
        assert_eq!(lire_date(t), None, "{t}");
    }
}

// ------------------------------------------------------------------ retards et fenêtre lue
/// Un train de la fausse API : numéro, voie prévue, voie réelle, heure prévue,
/// retard connu.
#[derive(Clone, Copy, Debug)]
struct Faux(u32, &'static str, &'static str, i64, Option<i64>);

impl Faux {
    /// Son départ réel, jamais avant l'heure.
    fn depart(&self) -> i64 {
        self.3 + self.4.unwrap_or(0).max(0) * MINUTE
    }
}

/// Répond comme l'API : trains dont l'heure **prévue** est dans la fenêtre, dans
/// l'ordre, `limite` au plus.
fn servir(trains: &[Faux], d: &Demande) -> Vec<u8> {
    let Demande::Departs { depuis, limite } = d else { panic!("{d:?}") };
    let date = |t: i64| {
        let h = heure_suisse(t);
        format!("{:04}-{:02}-{:02}T{}+0100", h.annee, h.mois, h.jour, h.heure_texte())
    };
    let mut lus: Vec<&Faux> = trains.iter().filter(|t| t.3 >= depuis - depuis.rem_euclid(60)).collect();
    lus.sort_by_key(|t| t.3);
    lus.truncate(*limite as usize);
    let lus: Vec<Value> = lus
        .into_iter()
        .map(|t| {
            json!({ "name": t.0.to_string(), "category": "IR", "number": t.0.to_string(), "to": "Hautepierre",
                "passList": [{ "station": { "id": "1", "name": null } }, { "station": { "id": "2", "name": "Hautepierre" } }],
                "stop": { "departure": date(t.3), "delay": t.4, "platform": t.1,
                    "prognosis": { "platform": t.2, "departure": t.4.map(|r| date(t.3 + r * MINUTE)) } } })
        })
        .collect();
    json!({ "station": { "id": SIERRE_API.to_string(), "name": "Valbourg" }, "stationboard": lus }).to_string().into_bytes()
}

/// Suit la voie 3 toutes les 10 secondes : à chaque instant, ce qui est montré.
/// Vérifie aussi qu'il part une requête par minute, pas plus.
fn suivre(de: i64, jusqu_a: i64, trains: impl Fn(i64) -> Vec<Faux>, mut voir: impl FnMut(i64, Option<String>)) {
    let mut b = Banc::new(SIERRE_API, "3", false, de);
    let mut requetes = 0;
    for t in (de..jusqu_a).step_by(10) {
        if let Some(d) = b.suivi.demande(t) {
            requetes += 1;
            assert_eq!(b.suivi.recevoir(t, Ok(&servir(&trains(t), &d))), Nouvelle::Rien);
        }
        voir(t, b.vue(t).2);
    }
    assert_eq!(requetes, (jusqu_a - de + MINUTE - 1) / MINUTE);
}

/// Un train en retard passe sur notre voie, ou son retard n'est annoncé
/// qu'après son heure prévue : il est montré quand même.
#[test]
fn retard_connu_apres_l_heure_prevue() {
    let suivant = Faux(90, "3", "3", a(22, 51), None);
    let deplace = |t: i64| vec![Faux(7, "2", if t < a(22, 45) { "2" } else { "3" }, a(22, 28), Some(20)), suivant];
    let annonce = |t: i64| vec![Faux(7, "3", "3", a(22, 28), (t >= a(22, 40)).then_some(20)), suivant];
    suivre(a(22, 20), a(22, 52), deplace, |t, vu| {
        let sept = (a(22, 45)..a(22, 49)).contains(&t);
        assert_eq!(vu.as_deref(), Some(if sept { "IR 7 22:28" } else { "IR 90 22:51" }), "{}", heure_suisse(t).heure_texte());
    });
    suivre(a(22, 20), a(22, 52), annonce, |t, vu| {
        let sept = t < a(22, 29) || (a(22, 40)..a(22, 49)).contains(&t);
        assert_eq!(vu.as_deref(), Some(if sept { "IR 7 22:28" } else { "IR 90 22:51" }), "{}", heure_suisse(t).heure_texte());
    });
}

/// Très grande gare, 110 départs par heure : un train très en retard ne cache
/// jamais les suivants. Il est suivi au moins deux heures.
#[test]
fn grand_retard_dans_une_grande_gare() {
    let voies = ["11", "12", "3", "14", "15", "16", "17", "18", "31", "32", "33", "34"];
    for (retard, de, jusqu_a) in [(118, a(19, 55), a(22, 5)), (240, a(21, 55), a(23, 30))] {
        let mut trains: Vec<Faux> = (0..800).map(|i| (i, voies[i % 12])).map(|(i, v)| Faux(1000 + i as u32, v, v, a(17, 0) + i as i64 * 33, Some(0))).collect();
        let tard = Faux(9999, "3", "3", a(20, 0), Some(retard));
        trains.push(tard);
        let nom = |t: &Faux| format!("IR {} {}", t.0, &heure_suisse(t.3).heure_texte()[..5]);
        let premier = |t: i64, sans: u32| {
            let restants = trains.iter().filter(|x| x.2 == "3" && x.0 != sans && x.depart() + MINUTE > t);
            restants.min_by_key(|x| (x.depart(), x.3)).map(nom)
        };
        suivre(de, jusqu_a, |_| trains.clone(), |t, vu| {
            let vrai = premier(t, 0);
            if t < a(22, 0) {
                assert_eq!(vu, vrai, "{retard} min, {}", heure_suisse(t).heure_texte());
            } else {
                assert!(vu == vrai || vu == premier(t, 9999), "{retard} min, {} : {vu:?}", heure_suisse(t).heure_texte());
            }
        });
    }
}

/// Petite gare : un train de notre voie reste suivi, quel que soit son retard.
/// Au clic, deux heures de retard au plus sont retrouvées.
#[test]
fn grand_retard_dans_une_petite_gare() {
    let trains = |retard: i64| (0..60).map(|h| Faux(100 + h, "1", "1", a(12, 0) + i64::from(h) * 1200, None)).chain([Faux(7, "3", "3", a(15, 0), Some(retard))]).collect::<Vec<_>>();
    suivre(a(14, 50), a(21, 2), |_| trains(360), |t, vu| {
        assert_eq!(vu.as_deref(), (t < a(21, 1)).then_some("IR 7 15:00"), "{}", heure_suisse(t).heure_texte());
    });
    suivre(a(16, 55), a(17, 10), |_| trains(125), |t, vu| {
        assert_eq!(vu.as_deref(), (t < a(17, 6)).then_some("IR 7 15:00"), "{}", heure_suisse(t).heure_texte());
    });
}

/// Un terminus en retard, d'une autre voie, est relu depuis son heure prévue :
/// amené sur la nôtre, il donne BINI.
#[test]
fn terminus_en_retard_amene_sur_notre_voie() {
    let arrivees = |voie: &str| {
        let mut v: Value = serde_json::from_slice(&reponse("arrivees_sierre_terminus_voie_3_modifie")).unwrap();
        v["stationboard"][7]["stop"]["delay"] = json!(40);
        v["stationboard"][7]["stop"]["prognosis"] = json!({ "platform": voie, "departure": "2026-12-28T23:48:00+0100" });
        v.to_string().into_bytes()
    };
    let mut b = Banc::new(SIERRE_API, "3", true, a(22, 52));
    let mut lues = Vec::new();
    for t in (a(22, 52)..a(23, 48)).step_by(2) {
        match b.suivi.demande(t) {
            Some(Demande::Departs { .. }) => drop(b.suivi.recevoir(t, Ok(&reponse("departs_sierre_terminus_voie_3_modifie")))),
            Some(Demande::Arrivees { depuis, .. }) => {
                // l'API ne rend que ce qui est prévu dans la fenêtre
                assert!(depuis <= a(23, 8), "{}", heure_suisse(t).heure_texte());
                lues.push(t);
                b.suivi.recevoir(t, Ok(&arrivees(if t < a(23, 30) { "1" } else { "3" })));
            }
            d => assert_eq!(d, None),
        }
        b.vue(t);
    }
    assert_eq!(b.vue(a(23, 48)), en_bini("R 91 23:08"));
    assert!(lues.len() <= 14, "{} lectures : une par minute seulement à l'approche", lues.len());
}

/// « -2 min » : un départ n'a jamais lieu avant l'heure affichée.
#[test]
fn depart_annonce_en_avance() {
    let trains = vec![Faux(7, "3", "3", a(22, 28), Some(-2)), Faux(90, "3", "3", a(22, 51), None)];
    suivre(a(22, 20), a(22, 31), |_| trains.clone(), |t, vu| {
        assert_eq!(vu.as_deref(), Some(if t < a(22, 29) { "IR 7 22:28" } else { "IR 90 22:51" }));
    });
}

/// Des nombres impossibles n'arrêtent pas le suivi et ne deviennent pas un retard.
#[test]
fn valeurs_impossibles() {
    let lire = |depart: &str, retard: Value, reel: Value| {
        let mut v: Value = serde_json::from_slice(&servir(&[Faux(7, "3", "3", a(22, 28), None)], &Demande::Departs { depuis: 0, limite: 1 })).unwrap();
        let stop = &mut v["stationboard"][0]["stop"];
        (stop["departure"], stop["delay"], stop["prognosis"]["departure"]) = (json!(depart), retard, reel);
        analyser(v.to_string().as_bytes(), SIERRE_API).unwrap().trains.first().map(|t| (t.reel, t.retard))
    };
    let bon = "2026-12-28T22:28:00+0100";
    for r in [i64::MAX, i64::MIN, 1_000_000, -1_000_000] {
        assert_eq!(lire(bon, json!(r), Value::Null), Some((a(22, 28), None)), "{r}");
    }
    assert_eq!(lire(bon, json!(600), Value::Null), Some((a(22, 28) + 600 * MINUTE, Some(600))));
    assert_eq!(lire(bon, json!(3), json!("9999-12-31T23:59:00+0100")), Some((a(22, 31), Some(3))));
    assert_eq!(lire(bon, json!(3), json!("2026-12-28T22:32:00+0100")), Some((a(22, 32), Some(3))));
    for d in ["2026-12-28T22:28:00+01999999999999999999", "2026-12-28T22:28:00+é1", "2026-12-28T99:99:99+0100", "2026-12-28T22:28:00"] {
        assert_eq!(lire(d, json!(0), Value::Null), None, "{d}");
    }
}

/// Gare sans nom et train sans destination : pas un terminus pour autant.
#[test]
fn arrivee_sans_nom_ni_destination() {
    let mut v: Value = serde_json::from_slice(&reponse("arrivees_sierre_terminus_voie_3_modifie")).unwrap();
    v["station"]["name"] = Value::Null;
    for t in v["stationboard"].as_array_mut().unwrap() {
        (t["to"], t["passList"]) = (Value::Null, Value::Null);
    }
    let mut b = Banc::new(SIERRE_API, "3", true, a(22, 40));
    b.departs(a(22, 40), &reponse("departs_sierre_terminus_voie_3_modifie"));
    b.arrivees(a(22, 40) + 2, v.to_string().as_bytes());
    assert_eq!(b.vue(a(22, 52)), en_train("R 91 00:08"));
}

/// Heure suisse sans le fuseau du PC : changements du 28.3 et du 31.10.2027.
#[test]
fn heure_d_ete() {
    let texte = |t: i64| {
        let h = heure_suisse(t);
        format!("{:04}-{:02}-{:02} {}", h.annee, h.mois, h.jour, h.heure_texte())
    };
    assert_eq!(texte(1_798_493_280), "2026-12-28 22:28:00");
    assert_eq!(texte(1_806_195_599), "2027-03-28 01:59:59");
    assert_eq!(texte(1_806_195_600), "2027-03-28 03:00:00");
    assert_eq!(texte(1_824_944_399), "2027-10-31 02:59:59");
    assert_eq!(texte(1_824_944_400), "2027-10-31 02:00:00");
    assert_eq!(texte(1_835_434_800), "2028-02-29 12:00:00");
    assert_eq!(texte(1_830_293_999), "2027-12-31 23:59:59");
}

#[test]
fn voies() {
    for (api, voie, attendu) in [
        ("3", "3", true),
        ("3A", "3", true),
        ("3A-C", "3", true),
        ("13AB", "13", true),
        ("13AB", "1", false),
        ("13", "3", false),
        ("41/42", "41", true),
        ("41/42", "42", true),
        ("41/42", "4", false),
        ("5!", "5", true),
        ("", "3", false),
        ("", "", false),
        ("Nord", "Nord", true),
        ("Nord", "3", false),
        ("3 bis", "3", false),
    ] {
        assert_eq!(meme_voie(api, voie), attendu, "« {api} » et « {voie} »");
        assert_eq!(meme_voie(voie, api), attendu);
    }
    let t = le(27, 22, 36);
    let trains = |voie: &str| {
        let mut b = Banc::new(8507000, voie, false, t);
        b.departs(t, &reponse("bern_voies_secteurs"));
        b.vue(t);
        // RE 7 : la liste des arrêts finit avant Luzern
        if let Some(d) = b.suivi.demande(t + 2) {
            assert!(matches!(d, Demande::Parcours(_)) && voie == "5", "{d:?}");
            b.suivi.recevoir(t + 2, Err(panne()));
        }
        b.vue(t + 2).2
    };
    assert_eq!(trains("13").as_deref(), Some("S 6 22:36"));
    assert_eq!(trains("5").as_deref(), Some("RE 7 22:36"));
    assert_eq!(trains("12").as_deref(), Some("IR 65 22:42"));
    assert_eq!(trains("1"), None);
}

// ------------------------------------------------------------------ BINI au terminus
/// Voie 3 : IR 90 de 22:51, terminus à 23:08, R 91 de 00:08.
fn terminus() -> Banc {
    let mut b = Banc::new(SIERRE_API, "3", true, a(22, 40));
    b.departs(a(22, 40), &reponse("departs_sierre_terminus_voie_3_modifie"));
    assert_eq!(b.vue(a(22, 40)).0, PhaseGare::Chargement, "pas de train affiché avant de connaître les arrivées");
    b.arrivees(a(22, 40) + 2, &reponse("arrivees_sierre_terminus_voie_3_modifie"));
    b
}

#[test]
fn terminus_puis_bini_puis_train_suivant() {
    let mut b = terminus();
    assert_eq!(b.vue(a(22, 51) + 59), en_train("IR 90 22:51"));
    // dès que le terminus est le prochain, et jusqu'à 10 minutes avant 00:08
    assert_eq!(b.vue(a(22, 52)), en_bini("R 91 23:08"));
    assert!(b.train(a(22, 52)).terminus);
    assert_eq!(b.vue(a(23, 57) + 59), en_bini("R 91 23:08"));
    assert_eq!(b.vue(a(23, 58)), en_train("R 91 00:08"));
    // écrasé : BINI ne revient pas, même si l'API redonne ce terminus
    let mut encore = b.suivi.clone();
    assert!(matches!(encore.demande(a(23, 59)), Some(Demande::Departs { .. })));
    encore.recevoir(a(23, 59), Ok(&reponse("departs_sierre_terminus_voie_3_modifie")));
    assert!(matches!(encore.demande(a(23, 59) + 2), Some(Demande::Arrivees { .. })));
    encore.recevoir(a(23, 59) + 2, Ok(&reponse("arrivees_sierre_terminus_voie_3_modifie")));
    assert_eq!(encore.vue(a(23, 59) + 2).phase, PhaseGare::Train);
}

/// Départ suivant proche : BINI tient au moins 2 minutes après l'arrivée.
#[test]
fn bini_deux_minutes_au_moins() {
    let mut b = Banc::new(SIERRE_API, "3", true, a(22, 40));
    let mut d: Value = serde_json::from_slice(&reponse("departs_sierre_terminus_voie_3_modifie")).unwrap();
    for t in d["stationboard"].as_array_mut().unwrap() {
        if t["name"] == "006240" {
            t["stop"]["departure"] = json!("2026-12-28T23:13:00+0100");
        }
    }
    b.departs(a(22, 40), d.to_string().as_bytes());
    b.arrivees(a(22, 40) + 2, &reponse("arrivees_sierre_terminus_voie_3_modifie"));
    assert_eq!(b.vue(a(23, 9) + 59), en_bini("R 91 23:08"));
    assert_eq!(b.vue(a(23, 10)), en_train("R 91 23:13"));
}

/// Sans train suivant, BINI reste sans fin ; l'arrivée sort des réponses, mais
/// pas de la mémoire.
#[test]
fn terminus_sans_train_suivant() {
    let mut b = Banc::new(SIERRE_API, "3", true, a(22, 52));
    b.departs(a(22, 52), &reponse("sierre_voie_3_sans_train_modifie"));
    b.arrivees(a(22, 52) + 2, &reponse("arrivees_sierre_terminus_voie_3_modifie"));
    let mut arrivees: Value = serde_json::from_slice(&reponse("arrivees_sierre_terminus_voie_3_modifie")).unwrap();
    arrivees["stationboard"].as_array_mut().unwrap().retain(|t| t["name"] != "006238");
    for t in (a(22, 53)..le(29, 5, 0)).step_by(10) {
        match b.suivi.demande(t) {
            Some(Demande::Departs { .. }) => drop(b.suivi.recevoir(t, Ok(&reponse("sierre_voie_3_sans_train_modifie")))),
            Some(_) if t < a(23, 8) => drop(b.suivi.recevoir(t, Ok(&reponse("arrivees_sierre_terminus_voie_3_modifie")))),
            Some(_) => drop(b.suivi.recevoir(t, Ok(arrivees.to_string().as_bytes()))),
            None => {}
        }
        assert_eq!(b.vue(t), en_bini("R 91 23:08"), "{:?}", heure_suisse(t));
    }
}

/// Annoncé, puis retiré avant d'arriver (ou envoyé sur une autre voie).
#[test]
fn terminus_qui_ne_vient_plus() {
    for ailleurs in [false, true] {
        let mut b = terminus();
        assert_eq!(b.vue(a(22, 52)), en_bini("R 91 23:08"));
        b.departs(a(22, 52), &reponse("departs_sierre_terminus_voie_3_modifie"));
        let mut r: Value = serde_json::from_slice(&reponse("arrivees_sierre_terminus_voie_3_modifie")).unwrap();
        if ailleurs {
            r["stationboard"][7]["stop"]["prognosis"]["platform"] = json!("1");
        } else {
            r["stationboard"].as_array_mut().unwrap().remove(7);
        }
        b.arrivees(a(22, 52) + 2, r.to_string().as_bytes());
        assert_eq!(b.vue(a(22, 53)), en_train("R 91 00:08"));
    }
}

/// Une rame qui arrive à la même minute sur la même voie et repart : on peut y
/// monter, donc pas de BINI. De même pour une arrivée supprimée.
#[test]
fn pas_de_bini_si_l_on_peut_monter() {
    let r: Value = serde_json::from_slice(&reponse("arrivees_sierre_terminus_voie_3_modifie")).unwrap();
    let mut reunie = r.clone();
    let mut autre = r["stationboard"][5].clone();
    (autre["name"], autre["stop"]["departure"]) = (json!("006300"), json!("2026-12-28T23:08:00+0100"));
    reunie["stationboard"].as_array_mut().unwrap().push(autre);
    let mut supprimee = r.clone();
    supprimee["stationboard"][7]["cancelled"] = json!(true);
    // change de numéro : une seule gare, mais une autre destination
    let mut numero = r.clone();
    numero["stationboard"][7]["to"] = json!("Monthey");
    for (r, bini) in [(r, true), (reunie, false), (supprimee, false), (numero, false)] {
        let mut b = Banc::new(SIERRE_API, "3", true, a(22, 40));
        b.departs(a(22, 40), &reponse("departs_sierre_terminus_voie_3_modifie"));
        b.arrivees(a(22, 40) + 2, r.to_string().as_bytes());
        assert_eq!(b.vue(a(22, 52)).1 == Cible::Bini, bini);
    }
}

/// Vraies arrivées : à Zürich, un terminus et un train qui change de numéro sur
/// la même voie ; à Genève-Aéroport, une arrivée oubliée par l'API.
#[test]
fn vrais_terminus() {
    let t = a(7, 0);
    let mut b = Banc::new(8503000, "12", true, t);
    let vide = r#"{"station":{"id":"8503000","name":"Zürich HB"},"stationboard":[]}"#;
    b.departs(t, vide.as_bytes());
    b.arrivees(t + 2, &reponse("arrivees_zuerich_terminus_et_changement_numero"));
    assert_eq!(b.vue(t + 2), en_bini("IC 1085 07:23"), "ligne sans numéro : celui du train");
    assert_eq!(b.vue(a(9, 0)), en_bini("IC 1085 07:23"), "l'IR 70 de 07:51 repart vers Sargans : il ne compte pas");

    let t = le(27, 22, 56);
    let mut b = Banc::new(8501026, "4", true, t);
    let vide = r#"{"station":{"id":"8501026","name":"Genève-Aéroport"},"stationboard":[]}"#;
    b.departs(t, vide.as_bytes());
    b.arrivees(t + 2, &reponse("arrivees_geneve_aeroport_terminus"));
    assert_eq!(b.vue(t + 2), en_bini("RE 34 23:00"));
    let t = le(27, 23, 3);
    b.departs(t, vide.as_bytes());
    b.arrivees(t + 30, &reponse("arrivees_geneve_aeroport_sans_datetime"));
    assert_eq!(b.vue(t + 30), en_bini("RE 34 23:00"), "gardé en mémoire");
    assert_eq!(b.vue(le(27, 23, 41)), en_bini("IR 95 23:51"));
}

#[test]
fn case_decochee_puis_recochee() {
    let mut b = terminus();
    assert_eq!(b.vue(a(22, 55)), en_bini("R 91 23:08"));
    b.suivi.regler(false, a(22, 55));
    assert_eq!(b.vue(a(22, 55)), en_train("R 91 00:08"), "le train suivant, tout de suite");
    b.suivi.regler(true, a(22, 56));
    assert_eq!(b.vue(a(22, 56)), en_bini("R 91 23:08"));
    assert!(matches!(b.demander(a(22, 56)), Demande::Departs { .. }));
    b.suivi.recevoir(a(22, 56), Ok(&reponse("departs_sierre_terminus_voie_3_modifie")));
    assert!(matches!(b.demander(a(22, 56) + 2), Demande::Arrivees { limite: 300, .. }), "arrivées relues aussitôt");
    // pendant une panne, décocher retire aussi BINI
    let mut b = terminus();
    b.vue(a(22, 55));
    b.echec(a(22, 55));
    assert_eq!(b.vue(le(29, 3, 0)), (PhaseGare::HorsLigne, Cible::Bini, Some("R 91 23:08".into()), Some("gare.hors_ligne_bini".into())));
    b.suivi.regler(false, le(29, 3, 0));
    assert_eq!(b.vue(le(29, 3, 0)).1, Cible::Bleu);
}

/// Panne pendant un BINI, bien après l'heure du train suivant : il reste ; à la
/// reprise, il est écrasé et ne revient pas.
#[test]
fn bini_pendant_une_panne() {
    let mut b = terminus();
    b.vue(a(22, 55));
    b.echec(a(23, 0));
    assert_eq!(b.vue(le(29, 0, 30)).1, Cible::Bini);
    b.departs(le(29, 0, 30), &reponse("sierre_ir95_2228"));
    assert_eq!(b.vue(le(29, 0, 30)).0, PhaseGare::AucunTrain);
}

// ------------------------------------------------------------------ destination hors de la liste
/// IR 13 à Winterthur : l'API annonce « St. Gallen », d'où le train vient.
#[test]
fn destination_deja_passee() {
    let t = a(7, 20);
    let mut b = Banc::new(8506000, "3", false, t);
    b.departs(t, &reponse("winterthur_destination_passee"));
    assert_eq!(b.vue(t).0, PhaseGare::Chargement, "destination à vérifier d'abord");
    let Demande::Parcours(p) = b.demander(t + 2) else { panic!() };
    assert_eq!(Demande::Parcours(p.clone()).chemin(), "trip");
    assert_eq!(Demande::Parcours(p).parametres(1), [("id", ".ojp-91-13.1.TA.124.j27".into()), ("date", "2026-12-28".into())]);
    b.suivi.recevoir(t + 2, Ok(&reponse("winterthur_parcours_3256")));
    assert_eq!(b.vue(t + 2), en_train("IR 13 07:24"));
    let mut v = valbourg();
    v["modules"][6]["palettes"]["40"] = json!({ "texte": "St. Gallen", "fond": "#2d327d", "couleur_texte": "#ffffff", "italique": false, "oeil": false });
    let c = b.composer(t + 2, &lire(&v));
    assert_eq!(c.positions[6], 61);
    assert!(manques(&c).iter().any(|m| m.contains("St. Gallen") && m.contains("déjà passé")), "{:?}", manques(&c));
    // une seule fois par train
    assert_eq!(b.suivi.demande(t + 5), None);
}

/// S 24 vers Thayngen : une gare plus loin que la fin de la liste. L'essai
/// manqué ne bloque pas l'affichage.
#[test]
fn destination_plus_loin() {
    let t = a(7, 10);
    let mut b = Banc::new(8506000, "8", false, t);
    b.departs(t, &reponse("winterthur_destination_passee"));
    b.vue(t);
    b.echec(t + 2);
    assert_eq!(b.nouvelles.last(), Some(&Nouvelle::Rien));
    let e = b.entree(t + 2);
    assert_eq!(e.train.destination, "Thayngen");
    assert!(!e.train.arrets.contains(&e.train.destination) && !b.suivi.destination_passee(&e.train));
}

// ------------------------------------------------------------------ composition
/// Ajoute des palettes à un module d'un tableau inventé.
fn imprimer(v: &mut Value, module: usize, textes: &[(usize, &str)]) {
    for (p, t) in textes {
        v["modules"][module]["palettes"][p.to_string()] =
            json!({ "texte": t, "fond": "#2d327d", "couleur_texte": "#ffffff", "italique": false, "oeil": false });
    }
}

/// Le tableau inventé de 7 modules, sans via ou à trois via.
fn a_vias(n: usize, textes: &[&[(usize, &str)]]) -> Arc<Panneau> {
    let mut v = valbourg();
    let modules = v["modules"].as_array_mut().unwrap();
    let (via1, via2) = (modules[3].clone(), modules[5].clone());
    modules.retain(|m| m["fonction"] != "via" && m["fonction"] != "remarque");
    for i in 0..n {
        let mut m = if i % 2 == 0 { via1.clone() } else { via2.clone() };
        (m["cle"], m["numero"], m["ligne"], m["x_mm"]) = (json!(format!("via{}", i + 1)), json!(i + 1), json!(1 + i / 2), json!(i % 2 * 751));
        (m["palettes"], m["obsoletes"]) = (json!({}), json!([]));
        modules.push(m);
    }
    for (i, m) in modules.iter_mut().enumerate() {
        m["rang"] = json!(i);
    }
    let nombre = modules.len();
    v["bini"] = json!([]);
    v["r4_attendu"] = json!(format!("4{}", "6".repeat(nombre - 1)));
    for (i, t) in textes.iter().enumerate() {
        imprimer(&mut v, 4 + i, t);
    }
    lire(&v)
}

const PARCOURS: [&str; 6] = ["Aubépine", "Belleroche", "Clairval", "Dentmarie", "Esserlin", "Hautepierre"];

#[test]
fn panneau_sans_via() {
    let p = a_vias(0, &[]);
    let c = composer(&p, &depart(("RZ", ""), &PARCOURS), "1", false);
    assert_eq!(textes(&p, &c), "22., 28, RZ, Hautepierre");
    assert_eq!(manques(&c), Vec::<String>::new(), "pas de module via : rien à signaler");
}

/// Trois via : le plus d'arrêts, dans l'ordre du parcours et de lecture.
#[test]
fn panneau_a_trois_via() {
    let p = a_vias(
        3,
        &[
            &[(1, "Clairval"), (2, "Aubépine Belleroche"), (3, "Belleroche Aubépine"), (4, "Aubépine Dentmarie Esserlin")],
            &[(1, "Clairval"), (2, "Aubépine"), (3, "Esserlin"), (4, "Clairval Hautepierre")],
            &[(1, "Dentmarie / Esserlin"), (2, "Aubépine"), (3, "Clairval – Esserlin")],
        ],
    );
    let c = composer(&p, &depart(("RZ", ""), &PARCOURS), "1", false);
    // les 5 arrêts, aucun deux fois ; « Clairval Hautepierre » contient la destination
    assert_eq!(textes(&p, &c), "22., 28, RZ, Hautepierre, Aubépine Belleroche, Clairval, Dentmarie / Esserlin");
    assert_eq!(c.positions[4..], [2, 1, 1]);
}

/// Départage à nombre d'arrêts égal, règle par règle (`ChoixVia::cle`).
#[test]
fn departage_des_via() {
    let choix = |textes: &[&[(usize, &str)]], arrets: &[&str], obsoletes: &[(usize, usize)]| {
        let p = a_vias(textes.len(), textes);
        let mut p = Panneau::clone(&p);
        for &(module, position) in obsoletes {
            p.modules[4 + module].obsoletes.insert(position);
        }
        composer(&p, &depart(("RZ", ""), arrets), "1", false).positions[4..].to_vec()
    };
    let tous: &[(usize, &str)] = &[(1, "Aubépine"), (2, "Belleroche"), (3, "Clairval"), (4, "Dentmarie"), (5, "Esserlin")];
    // 5. et 3. : le plus proche, puis le dernier avant la destination
    assert_eq!(choix(&[tous, tous], &PARCOURS, &[]), [1, 5]);
    assert_eq!(choix(&[tous, tous, tous], &PARCOURS, &[]), [1, 2, 5]);
    // 1. le nombre d'arrêts passe avant tout, obsolète ou non
    let paire: &[(usize, &str)] = &[(1, "Aubépine"), (9, "Aubépine Belleroche")];
    assert_eq!(choix(&[paire, tous], &PARCOURS, &[(0, 9)]), [9, 5]);
    // 2. à nombre égal, les palettes valables
    assert_eq!(choix(&[tous, tous], &PARCOURS, &[(1, 5)]), [1, 4]);
    // 4. une gare par module plutôt que deux sur une palette et un module vide
    let double: &[(usize, &str)] = &[(1, "Aubépine Belleroche"), (2, "Aubépine"), (3, "Belleroche")];
    assert_eq!(choix(&[double, double], &["Aubépine", "Belleroche", "Hautepierre"], &[]), [2, 3]);
    // 6. le premier module, la plus petite position
    let meme: &[(usize, &str)] = &[(7, "Aubépine"), (8, "Aubépine")];
    assert_eq!(choix(&[meme, meme], &["Aubépine", "Hautepierre"], &[]), [7, 61]);
    assert_eq!(choix(&[meme, meme], &["Aubépine", "Hautepierre"], &[(0, 7)]), [8, 61], "au même texte, la valable");
    assert_eq!(choix(&[meme, meme], &["Aubépine", "Hautepierre"], &[(0, 7), (0, 8)]), [61, 7]);
    // l'ordre du parcours : pas d'arrêt plus proche dans un module plus bas
    assert_eq!(choix(&[&[(1, "Dentmarie")], &[(1, "Aubépine")]], &PARCOURS, &[]), [1, 61]);
    // rien à montrer
    assert_eq!(choix(&[tous], &["Hautepierre"], &[]), [61]);
}

/// Valable d'abord, obsolète si elle est la seule exacte, jamais un texte proche.
#[test]
fn palettes_exactes_seulement() {
    let p = lire(&valbourg());
    let c = composer(&p, &depart(("Navette", "bleue"), &["Montclair", "Vieux-Moulin"]), "1", false);
    assert_eq!(c.positions, [22, 28, 5, 12, 61, 61, 32]);
    assert_eq!(c.obsoletes, visees(&[("categorie", 5), ("destination", 32)]));
    let c = composer(&p, &depart(("RZ", "4"), &["Montclair-Gare", "Hautepierre-Ville"]), "1", false);
    assert_eq!(c.positions, [22, 28, 4, 61, 61, 61, 61]);
    assert_eq!(
        manques(&c),
        ["Destination : pas de palette « Hautepierre-Ville », module au bleu.", "Via 1 : pas de palette « Montclair-Gare », module au bleu."]
    );
    // via 2 : « Montclair » n'y existe qu'en obsolète, via 1 l'a valable
    let c = composer(&p, &depart(("RZ", ""), &["Rochebrune", "Montclair", "Hautepierre"]), "1", false);
    assert_eq!((c.positions[3], c.positions[5], c.positions[6]), (13, 21, 30));
    assert_eq!(c.obsoletes, visees(&[("via2", 21)]));
}

/// Même gare écrite autrement : seulement les règles de `Nom`. Gares inventées,
/// sauf les deux de la table, dont les palettes sont à Sierre.
#[test]
fn equivalences_de_noms() {
    let palettes: &[(usize, &str)] = &[
        (40, "St-Aubépin"),
        (41, "Yverdon"),
        (42, "Hautbois/Hochholz"),
        (43, "Clairval"),
        (44, "Grübel"),
        (45, "Belleroche Aéroport"),
        (46, "Paris"),
        (47, "Dentmarie SG"),
        (48, "St.Esserlin"),
        (49, "Montclair HB"),
    ];
    let mut v = valbourg();
    imprimer(&mut v, 6, palettes);
    let p = lire(&v);
    let destination = |nom: &str| composer(&p, &depart(("RZ", ""), &[nom]), "1", false).positions[6];
    for (api, attendu) in [
        ("St-Aubépin (Suisse)", 40),
        ("Yverdon-les-Bains", 41),
        ("Hautbois/Hochholz", 42),
        ("Clairval/Klarental", 43),
        ("Grübel BE", 44),
        ("Belleroche-Aéroport", 45),
        ("Paris Gare de Lyon", 46),
        ("Dentmarie SG", 47),
        ("St. Esserlin", 48),
        ("Montclair HB", 49),
        // pas la même gare
        ("Grubel AG", 61),
        ("Belleroche", 61),
        ("Dentmarie ZH", 61),
        ("Montclair Nord", 61),
        ("Montclair", 61),
        ("Hochholz", 61),
        ("", 61),
    ] {
        assert_eq!(destination(api), attendu, "{api}");
    }
}

/// Zone gauche, texte et cartouche se lisent ensemble : « S7 » n'existe parfois
/// que dans la zone gauche.
#[test]
fn categorie_dans_la_zone_gauche() {
    let mut v = valbourg();
    let zone = |z: &str, t: &str| json!({ "texte": t, "fond": "#2d327d", "couleur_texte": "#ffffff", "italique": false, "oeil": false, "zone_gauche": z, "zone_gauche_fond": "#ffffff" });
    for (n, z, t) in [(10, "Z7", ""), (11, "Z 8", ""), (12, "Z", "Voie des Lilas"), (13, "Z", ""), (14, "RE", "RegioExpress"), (15, "R", "Regio"), (16, "R3", "Regio")] {
        v["modules"][2]["palettes"][n.to_string()] = zone(z, t);
    }
    let p = lire(&v);
    let categorie = |c: &str, l: &str| composer(&p, &depart((c, l), &["Hautepierre"]), "1", false).positions[2];
    let essais = [("Z", "7", 10), ("Z", "8", 11), ("Z", "9", 13), ("Z", "", 13), ("RE", "33", 14), ("R", "91", 15), ("R", "3", 16), ("IR", "95", 61)];
    for (c, l, attendu) in essais {
        assert_eq!(categorie(c, l), attendu, "{c} {l}");
    }
}

/// Sans module de retard, ou avec un module de retard sans texte : au bleu, et dit.
#[test]
fn retard_et_suppression_sans_palette() {
    let mut t = depart(("RZ", ""), &["Hautepierre"]);
    t.retard = Some(4);
    let p = lire(&valbourg()); // pas de module de retard
    assert_eq!(manques(&composer(&p, &t, "1", false)), ["« retard 4 min » : aucun module de ce tableau ne peut le montrer."]);
    // trop court pour être montré : rien ne manque
    let court = Train { retard: Some(2), ..t.clone() };
    assert_eq!(manques(&composer(&p, &court, "1", false)), Vec::<String>::new());
    let mut v = hautepierre();
    imprimer(&mut v, 5, &[(1, "Hautepierre")]);
    assert_eq!(composer(&lire(&v), &court, "1", false).positions[2], 39);
    assert_eq!(composer(&lire(&v), &t, "1", false).positions[2], 1, "« env. 5 min plus tard » est la plus proche");
    v["modules"][2]["palettes"] = json!({});
    let c = composer(&lire(&v), &t, "1", false);
    assert_eq!((c.positions[2], manques(&c)), (39, vec!["Retard : pas de palette « retard 4 min », module au bleu.".to_owned()]));
    // suppression : jamais un retard à la place
    t.supprime = true;
    let c = composer(&lire(&hautepierre()), &t, "1", false);
    assert_eq!(c.positions[2], 39);
    assert!(manques(&c).contains(&"Retard : pas de palette « supprimé », module au bleu.".to_owned()));
    // annoncée par une remarque quand le module de retard manque
    let mut v = valbourg();
    imprimer(&mut v, 4, &[(9, "Train supprimé")]);
    let c = composer(&lire(&v), &t, "1", false);
    assert_eq!((c.positions[4], manques(&c)), (9, vec![]));
}

/// Suppression : la palette désignée par le fichier passe avant le texte.
#[test]
fn suppression_designee_par_le_fichier() {
    let mut t = depart(("RZ", ""), &["Rochebrune", "Hautepierre"]);
    t.supprime = true;
    let mut v = valbourg();
    imprimer(&mut v, 2, &[(8, "Train supprimé"), (9, "Ne roule pas")]);
    imprimer(&mut v, 4, &[(9, "Dort au dépôt")]);
    let positions = |v: &Value| {
        let c = composer(&lire(v), &t, "1", false);
        assert!(!manques(&c).iter().any(|m| m.contains("supprimé")), "{:?}", manques(&c));
        (c.positions[2], c.positions[4], c.obsoletes)
    };
    assert_eq!(positions(&v), (8, 61, vec![]), "absente : cherchée par le texte");
    v["suppression"] = json!([{ "module": "remarque", "position": 9 }, { "module": "categorie", "position": 9 }]);
    assert_eq!(positions(&v), (4, 9, vec![]), "la première de la liste");
    // obsolète : la suivante, valable ; toutes obsolètes : la première, signalée
    v["modules"][4]["obsoletes"] = json!([9]);
    assert_eq!(positions(&v), (9, 61, vec![]));
    v["modules"][2]["obsoletes"] = json!([5, 9]);
    assert_eq!(positions(&v), (4, 9, visees(&[("remarque", 9)])));
    // dans un module via : l'annonce reste, aucun arrêt ne la recouvre
    v["suppression"] = json!([{ "module": "via1", "position": 12 }]);
    let c = composer(&lire(&v), &t, "1", false);
    assert_eq!((c.positions[3], c.positions[5]), (12, 61));
    // un train qui roule n'est pas concerné
    t.supprime = false;
    assert_eq!(composer(&lire(&v), &t, "1", false).positions[3], 13);
}

/// Famille désignée : après la ligne exacte, avant le texte de la famille.
#[test]
fn famille_designee_par_le_fichier() {
    let mut v = valbourg();
    imprimer(&mut v, 2, &[(10, "Z7"), (11, "Z"), (12, "Trains de la vallée")]);
    let categorie = |v: &Value, c: &str, l: &str| {
        let c = composer(&lire(v), &depart((c, l), &["Hautepierre"]), "1", false);
        (c.positions[2], c.obsoletes.len(), c.manques.len())
    };
    assert_eq!((categorie(&v, "Z", "9"), categorie(&v, "V", "9")), ((11, 0, 0), (61, 0, 1)), "absente : le texte");
    v["modules"][2]["familles"] = json!({ "Z": 12, "V": 12 });
    assert_eq!(categorie(&v, "Z", "7"), (10, 0, 0), "la ligne exacte d'abord");
    assert_eq!((categorie(&v, "Z", "9"), categorie(&v, "Z", ""), categorie(&v, "V", "9")), ((12, 0, 0), (12, 0, 0), (12, 0, 0)));
    assert_eq!(categorie(&v, "W", "9"), (61, 0, 1), "famille non désignée");
    v["modules"][2]["obsoletes"] = json!([12]);
    assert_eq!(categorie(&v, "V", "9"), (12, 1, 0), "obsolète : employée et signalée");
}

/// Deux trains superposés sur un tableau double : seul le bloc du haut sert.
#[test]
fn tableau_double() {
    let mut v = hautepierre();
    imprimer(&mut v, 5, &[(1, "Hautepierre")]);
    let haut = v["modules"].as_array().unwrap().clone();
    for (i, m) in haut.iter().enumerate() {
        let mut m = m.clone();
        let cle = format!("{}2", m["cle"].as_str().unwrap());
        (m["cle"], m["numero"], m["ligne"], m["rang"]) = (json!(cle), json!(2), json!(m["ligne"].as_u64().unwrap() + 2), json!(6 + i));
        v["modules"].as_array_mut().unwrap().push(m);
    }
    v["r4_attendu"] = json!("464666464666");
    let c = composer(&lire(&v), &depart(("RZ", ""), &["Valbourg", "Hautepierre"]), "1", false);
    assert_eq!(c.positions, [22, 28, 39, 9, 2, 1, 39, 61, 39, 61, 61, 61]);
}

/// Essai local sur de vrais tableaux importés, jamais dans le dépôt :
/// `FLAPFLAP_PANNEAUX=<dossier> cargo test -p flapflap-core --test horaire -- --ignored --nocapture`.
#[test]
#[ignore = "demande FLAPFLAP_PANNEAUX, un dossier de tableaux importés"]
fn tableaux_importes() {
    let dossier = std::env::var("FLAPFLAP_PANNEAUX").expect("FLAPFLAP_PANNEAUX");
    let (panneaux, refus) = charger_dossier(dossier.as_ref());
    assert!(!panneaux.is_empty());
    refus.iter().for_each(|r| println!("refusé : {r}"));
    let mut bilan = std::collections::BTreeMap::<&str, usize>::new();
    for p in &panneaux {
        let m = |c: &str, l: &str, retard: Option<i64>, supprime: bool| {
            let mut t = depart((c, l), &["Olten", "Bern", "Zürich HB"]);
            (t.retard, t.supprime) = (retard, supprime);
            let c = composer(p, &t, "3", false);
            p.message(20, &c.positions).unwrap();
            c
        };
        let a_un = |f: &str, c: &Composee| {
            let i = p.modules.iter().position(|m| serde_json::to_value(m.fonction).unwrap() == f);
            i.is_some_and(|i| c.positions[i] != p.modules[i].neutre() as i32)
        };
        for (nom, vrai) in [
            ("retard 7", a_un("retard", &m("IR", "95", Some(7), false))),
            ("suppression", !m("IR", "95", None, true).manques.iter().any(|x| x.to_string().contains("supprimé"))),
            ("IR", a_un("categorie", &m("IR", "95", None, false))),
            ("IC", a_un("categorie", &m("IC", "5", None, false))),
            ("RE", a_un("categorie", &m("RE", "33", None, false))),
            ("R", a_un("categorie", &m("R", "91", None, false))),
            ("S sans numéro connu", a_un("categorie", &m("S", "99", None, false))),
            ("S 3", a_un("categorie", &m("S", "3", None, false))),
            ("heure", a_un("heure", &m("S", "3", None, false))),
            ("minute", a_un("minute", &m("S", "3", None, false))),
        ] {
            *bilan.entry(nom).or_default() += usize::from(vrai);
        }
    }
    println!("{} tableaux ; trouvés : {bilan:#?}", panneaux.len());
}
