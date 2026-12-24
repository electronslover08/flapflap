//! Protocole COTAP-I : chaque fonction comparée aux résultats de
//! fia_flapflap.py (outils/generer_cas_tests.py).

mod commun;

use commun::{cas, chaines, liste, octets, opt_texte, rendus, texte};
use flapflap_core::cotapi::*;
use flapflap_core::tables::tables;

#[test]
fn trames_d_affichage() {
    let cas = liste("affichage");
    assert!(cas.len() > 600);
    for c in cas {
        let positions: Vec<i32> =
            c["positions"].as_array().unwrap().iter().map(|p| p.as_i64().unwrap() as i32).collect();
        let face = codes_face(&positions).unwrap();
        assert_eq!(face, texte(&c["codes"]), "{positions:?}");
        let adresse = c["adresse"].as_u64().unwrap() as u8;
        assert_eq!(message_affichage(adresse, &[&face]).unwrap(), octets(&texte(&c["trame"])));
    }
}

#[test]
fn erreurs_memes_messages() {
    let e = &cas()["erreurs"];
    assert_eq!(codes_face(&[0; 7]).unwrap_err().to_string(), texte(&e["codes_face_longueur"]));
    assert_eq!(code_palette(40, 40).unwrap_err().to_string(), texte(&e["code_hors_plage"]));
    assert_eq!(code_palette(62, 70).unwrap_err().to_string(), texte(&e["code_hors_plage_62"]));
    assert_eq!(verifier_codes("AB\x01CD").unwrap_err().to_string(), texte(&e["codes_controle"]));
    assert_eq!(verifier_codes("AB`CD").unwrap_err().to_string(), texte(&e["codes_hors_table"]));
    assert_eq!(verifier_adresse(256).unwrap_err().to_string(), texte(&e["adresse"]));
    assert_eq!(position_minute(60).unwrap_err().to_string(), texte(&e["minute"]));
    assert!(message_affichage(20, &["AB\x04CDEFG"]).is_err());
    assert!(message_affichage(20, &[]).is_err());
}

#[test]
fn trames_de_questions() {
    for c in liste("questions") {
        let adresse = c["adresse"].as_u64().unwrap() as u8;
        let q = texte(&c["questions"]);
        assert_eq!(message_questions(adresse, &q).unwrap(), octets(&texte(&c["trame"])));
        assert_eq!(decouper_questions(&q), chaines(&c["decoupees"]));
    }
}

#[test]
fn analyse_des_reponses() {
    for c in liste("analyser") {
        let (adresse, reponses) = analyser_reponse(&octets(&texte(&c["entree"])));
        assert_eq!(adresse, opt_texte(&c["adresse"]), "{}", c["entree"]);
        assert_eq!(reponses, chaines(&c["reponses"]), "{}", c["entree"]);
    }
}

#[test]
fn controle_de_forme_des_reponses() {
    let cas = liste("reponse_valide");
    assert!(cas.len() > 400);
    for c in cas {
        let q = texte(&c["question"]);
        let rep = texte(&c["rep"]);
        let longueur = c["longueur"].as_u64().map(|n| n as usize);
        assert_eq!(
            reponse_valide(&q, &rep, longueur),
            c["valide"].as_bool().unwrap(),
            "{q} {rep:?} {longueur:?}"
        );
    }
}

#[test]
fn decodeurs_sur_toutes_les_valeurs() {
    for c in liste("decodeurs") {
        let q = texte(&c["question"]);
        let code = texte(&c["code"]).chars().next().unwrap();
        assert_eq!(rendus(decodeur(&q).unwrap()(code)), chaines(&c["messages"]), "{q} {code}");
    }
    for c in liste("caractere_status") {
        let attendu = opt_texte(&c["car"]).map(|s| s.chars().next().unwrap());
        assert_eq!(caractere_status(&texte(&c["rep"]), &texte(&c["question"])), attendu);
    }
}

#[test]
fn lignes_de_relecture() {
    for c in liste("lignes_readback") {
        assert_eq!(
            lignes_readback(&texte(&c["rep"]), &texte(&c["question"])),
            chaines(&c["lignes"]),
            "{}",
            c["rep"]
        );
    }
}

#[test]
fn formatage_et_alertes() {
    for c in liste("formater") {
        let q = chaines(&c["questions"]);
        let r = chaines(&c["reponses"]);
        assert_eq!(rendus(formater_reponses(&q, &r)), chaines(&c["lignes"]), "{q:?} {r:?}");
        assert_eq!(rendus(alertes_etat(&q, &r)), chaines(&c["alertes"]), "{q:?} {r:?}");
    }
    for c in liste("alertes") {
        let q = chaines(&c["questions"]);
        let r = chaines(&c["reponses"]);
        assert_eq!(rendus(alertes_etat(&q, &r)), chaines(&c["alertes"]), "{r:?}");
    }
}

#[test]
fn description_r2() {
    for c in liste("decrire_r2") {
        assert_eq!(rendus(decrire_r2(&chaines(&c["lignes"]))), chaines(&c["description"]));
    }
}

#[test]
fn octets_lisibles() {
    for c in liste("lisible") {
        let o = octets(&texte(&c["octets"]));
        assert_eq!(lisible(&o), texte(&c["lisible"]));
        assert_eq!(hexa(&o), texte(&c["hexa"]));
    }
}

#[test]
fn textes_et_codes_de_chaque_position() {
    let t = tables();
    for c in liste("textes") {
        let champ = t.champ(&texte(&c["cle"])).unwrap();
        let pos = c["position"].as_i64().unwrap() as i32;
        assert_eq!(texte_position(champ, pos).to_string(), texte(&c["texte"]));
        let code = texte(&c["code"]).chars().next().unwrap();
        assert_eq!(code_palette(champ.positions, pos).unwrap(), code);
        if pos >= 0 {
            assert_eq!(position_depuis_code(champ.positions, code), Some(pos as usize));
        }
    }
}

#[test]
fn rouleau_des_minutes() {
    let m = &cas()["minutes"];
    for (minute, p) in m["position_minute"].as_array().unwrap().iter().enumerate() {
        assert_eq!(position_minute(minute as i64).unwrap() as i64, p.as_i64().unwrap());
    }
    for (pos, minute) in m["minute_depuis_position"].as_array().unwrap().iter().enumerate() {
        assert_eq!(minute_depuis_position(pos).map(u64::from), minute.as_u64());
    }
}
