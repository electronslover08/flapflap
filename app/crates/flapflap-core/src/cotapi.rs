//! Protocole hôte du contrôleur COTAP-I (doc. 0100.054.03) : trames
//! d'affichage et de questions, analyse et contrôle des réponses, décodage des
//! status S0-S4 et des relectures R1-R4, alertes.
//!
//! Portage de fia_flapflap.py, fonction par fonction et avec les mêmes
//! messages ; vérifié par les cas produits par outils/generer_cas_tests.py.
//!
//! ```text
//! <SOH><DC2>aaa<STX><ERP>ffffffff<EOT>     (tableau de Sierre : une seule face)
//! ```
//! ERP (efface l'image, curseur au début) est indispensable : EOT ne ramène
//! pas le curseur du contrôleur au début (§2.3, §2.6) ; sans ERP, seul le 1er
//! message après la mise sous tension s'afficherait.

use crate::message::{liste, Message, Param, POINT_VIRGULE, VIRGULE};
use crate::msg;
use crate::panneau::Panneau;
use crate::tables::{tables, Champ, POSITION_ABSENTE};
use std::time::Duration;

// --- caractères de contrôle (doc. 0100.054.03, chap. 4)
pub const SOH: u8 = 0x01;
pub const STX: u8 = 0x02;
pub const EOT: u8 = 0x04;
pub const HOME: u8 = 0x08;
pub const NL: u8 = 0x0A;
pub const ERP: u8 = 0x0C;
pub const CR: u8 = 0x0D;
pub const DC2: u8 = 0x12;
pub const DC3: u8 = 0x13;
/// Caractères permis dans un bloc STX ou DC3 : 0x20 (neutre) à 0x5F.
pub const CODE_MIN: u8 = 0x20;
pub const CODE_MAX: u8 = 0x5F;

/// Nombre de modules d'une face à Sierre (heure, minute, retard, catégorie,
/// via 1, remarque, via 2, destination). Un autre tableau : `Panneau::modules`.
pub const NB_MODULES: usize = 8;
/// Adresse du tableau de Sierre (cavaliers J1).
pub const ADRESSE_DEFAUT: u8 = 20;
/// Sans dialogue pendant 8 min, le tableau se met au neutre : en « envoi
/// seul », l'affichage est renvoyé toutes les 3 min.
pub const INTERVALLE_RENVOI: Duration = Duration::from_secs(180);
/// En relecture : S0 chaque minute.
pub const INTERVALLE_MAINTIEN: Duration = Duration::from_secs(60);
/// Attente après un BREAK avant d'envoyer l'affichage (durée non documentée).
pub const DELAI_APRES_BREAK: Duration = Duration::from_secs(2);
/// Une question par message, redemandée jusqu'à 3 fois.
pub const ESSAIS_QUESTION: u32 = 3;
/// Pause après un message de commandes seules (M2...), qui n'a pas de réponse.
pub const PAUSE_COMMANDES: Duration = Duration::from_millis(50);
/// Octets de la FIFO d'émission d'un UART 16550 / adaptateur USB.
pub const FIFO_EMISSION: u32 = 16;

/// Caractère ASCII à envoyer pour une position de palette.
pub fn code_palette(nb_positions: usize, position: i32) -> Result<char, Message> {
    let t = tables();
    if position == POSITION_ABSENTE {
        return Ok(t.absent);
    }
    let table = t.codes(nb_positions).as_bytes();
    match usize::try_from(position).ok().and_then(|p| table.get(p)) {
        Some(&c) => Ok(c as char),
        None => Err(msg!(
            "cotapi.position_hors_plage",
            position = position.to_string(),
            max = (table.len() - 1).to_string(),
            positions = nb_positions.to_string(),
        )),
    }
}

/// Position d'un code reçu (None : code absent de la table du module).
pub fn position_depuis_code(nb_positions: usize, code: char) -> Option<usize> {
    let t = tables();
    t.codes(nb_positions).find(code).or_else(|| t.codes_40_relus.get(&code).copied().filter(|_| nb_positions == 40))
}

/// Le rouleau des minutes commence à 31 : pos 0 = 31 ... pos 28 = 59,
/// pos 29 = vide, pos 30 = 00 ... pos 60 = 30, pos 61 = neutre.
pub fn position_minute(minute: i64) -> Result<i32, Message> {
    if !(0..=59).contains(&minute) {
        return Err(msg!("cotapi.minute_invalide", minute = minute.to_string()));
    }
    Ok(if minute >= 31 { minute - 31 } else { minute + 30 } as i32)
}

pub fn minute_depuis_position(pos: usize) -> Option<u32> {
    match pos {
        0..=28 => Some(pos as u32 + 31),
        30..=60 => Some(pos as u32 - 30),
        _ => None,
    }
}

/// Texte d'une position, comme dans le journal : celui de la palette (jamais
/// traduit) ou un message (module absent, neutre, palette vide).
pub fn texte_position(champ: &Champ, pos: i32) -> Param {
    if pos == POSITION_ABSENTE {
        return msg!("cotapi.module_absent").into();
    }
    if pos == champ.neutre() {
        return msg!("cotapi.neutre").into();
    }
    match usize::try_from(pos).ok().and_then(|p| champ.texte(p)) {
        Some(t) => t.into(),
        None => msg!("cotapi.palette_vide").into(),
    }
}

/// Adresse saisie -> adresse du message (0-255).
pub fn verifier_adresse(adresse: i64) -> Result<u8, Message> {
    u8::try_from(adresse).map_err(|_| msg!("cotapi.adresse_invalide", adresse = adresse.to_string()))
}

pub fn verifier_codes(codes: &str) -> Result<(), Message> {
    for (i, ch) in codes.chars().enumerate() {
        let o = ch as u32;
        if !(CODE_MIN as u32..=CODE_MAX as u32).contains(&o) {
            return Err(msg!("cotapi.code_interdit", code = format!("{o:02X}"), position = i.to_string()));
        }
    }
    Ok(())
}

fn entete(adresse: u8) -> Vec<u8> {
    let mut m = vec![SOH, DC2];
    m.extend_from_slice(format!("{adresse:03}").as_bytes());
    m
}

/// `<SOH><DC2>aaa<STX><ERP>face1[<NL>face2]<EOT>`. Le positionnement des
/// palettes n'a lieu qu'après EOT (§2.9) : effacer l'image en mémoire (ERP)
/// ne fait pas passer les palettes par le neutre.
pub fn message_affichage(adresse: u8, faces: &[&str]) -> Result<Vec<u8>, Message> {
    if faces.is_empty() {
        return Err(msg!("cotapi.face_necessaire"));
    }
    for f in faces {
        verifier_codes(f)?;
    }
    let mut m = entete(adresse);
    m.extend_from_slice(&[STX, ERP]);
    m.extend_from_slice(faces.join("\n").as_bytes());
    m.push(EOT);
    Ok(m)
}

/// `<SOH><DC2>aaa<DC3>questions<EOT>` (ex. « M2S0S1R4 »).
pub fn message_questions(adresse: u8, questions: &str) -> Result<Vec<u8>, Message> {
    verifier_codes(questions)?;
    let mut m = entete(adresse);
    m.push(DC3);
    m.extend_from_slice(questions.as_bytes());
    m.push(EOT);
    Ok(m)
}

/// Les 8 codes d'une face de Sierre, dans l'ordre des modules.
pub fn codes_face(positions: &[i32]) -> Result<String, Message> {
    Panneau::sierre().codes_face(positions)
}

/// Octets lisibles : `<SOH><DC2>020<STX>...`.
pub fn lisible(data: &[u8]) -> String {
    let mut out = String::new();
    for &b in data {
        let nom = match b {
            SOH => "<SOH>",
            STX => "<STX>",
            EOT => "<EOT>",
            NL => "<NL>",
            HOME => "<HOME>",
            ERP => "<ERP>",
            DC2 => "<DC2>",
            DC3 => "<DC3>",
            CR => "<CR>",
            0x20 => "<_>",
            0x21..=0x7E => {
                out.push(b as char);
                continue;
            }
            _ => {
                out.push_str(&format!("<{b:02X}>"));
                continue;
            }
        };
        out.push_str(nom);
    }
    out
}

/// « 01 12 30 ... » (majuscules).
pub fn hexa(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}

/// Décodage ASCII strict : un octet ≥ 0x80 devient U+FFFD (comme
/// `bytes.decode("ascii", "replace")`).
fn ascii(data: &[u8]) -> String {
    data.iter().map(|&b| if b < 0x80 { b as char } else { '\u{FFFD}' }).collect()
}

/// Découpe `<SOH><DC2>aaa<STX>rep1<STX>rep2...<EOT>` -> (adresse, réponses).
/// Tolère le mode M0 (NL avant chaque séparateur).
pub fn analyser_reponse(data: &[u8]) -> (Option<String>, Vec<String>) {
    let Some(debut) = data.iter().position(|&b| b == SOH) else {
        return (None, Vec::new());
    };
    let mut data = &data[debut + 1..];
    if let Some(fin) = data.iter().position(|&b| b == EOT) {
        data = &data[..fin];
    }
    let mut adresse = None;
    if data.first() == Some(&DC2) && data.len() >= 4 {
        adresse = Some(ascii(&data[1..4]));
        data = &data[4..];
    }
    let reponses = data
        .split(|&b| b == STX)
        .skip(1)
        .map(|m| {
            let r = ascii(m);
            r.strip_suffix('\n').map(str::to_owned).unwrap_or(r)
        })
        .collect();
    (adresse, reponses)
}

// --------------------------------------------------- décodage des status (§3.3-3.7)
fn bits(c: char) -> u32 {
    c as u32 & 0x1F
}

fn ou(msgs: Vec<Message>, defaut: Message) -> Vec<Message> {
    if msgs.is_empty() {
        vec![defaut]
    } else {
        msgs
    }
}

pub fn decoder_s0(c: char) -> Vec<Message> {
    let b = bits(c);
    let mut m = Vec::new();
    if b & 0x10 != 0 {
        m.push(msg!("cotapi.s0.et"));
    }
    if b & 0x08 != 0 {
        m.push(msg!("cotapi.s0.ad"));
    }
    if b & 0x04 != 0 {
        m.push(msg!("cotapi.s0.lc"));
    }
    if b & 0x02 != 0 {
        m.push(msg!("cotapi.s0.pf"));
    }
    if b & 0x01 != 0 {
        m.push(msg!("cotapi.s0.to"));
    }
    ou(m, msg!("cotapi.s0.ok"))
}

/// S0 sans le bit AD. À Sierre, le contrôleur cherche 8 modules qui n'existent
/// pas : AD est toujours levé, et R1 dit la même chose module par module.
fn sans_ad(c: char) -> char {
    char::from_u32(c as u32 & !0x08).unwrap_or(c)
}

pub fn decoder_s1(c: char) -> Vec<Message> {
    let b = bits(c);
    let mut m = Vec::new();
    if b & 0x04 != 0 {
        m.push(msg!("cotapi.s1.fe"));
    }
    if b & 0x02 != 0 {
        m.push(msg!("cotapi.s1.oe"));
    }
    if b & 0x01 != 0 {
        m.push(msg!("cotapi.s1.pe"));
    }
    ou(m, msg!("cotapi.s1.ok"))
}

pub fn decoder_s2(c: char) -> Vec<Message> {
    let b = bits(c);
    let noms = [msg!("cotapi.s2.fsp0"), msg!("cotapi.s2.fsp1"), msg!("cotapi.s2.fsp2")];
    let actifs: Vec<Message> =
        noms.into_iter().enumerate().filter(|(i, _)| b & (1 << i) != 0).map(|(_, n)| n).collect();
    if actifs.is_empty() {
        vec![msg!("cotapi.s2.off")]
    } else {
        vec![msg!("cotapi.s2.on", sorties = liste(actifs, VIRGULE))]
    }
}

pub fn decoder_s3(c: char) -> Vec<Message> {
    let b = bits(c);
    let mut m = Vec::new();
    if b & 0x04 != 0 {
        m.push(msg!("cotapi.s3.test"));
    }
    if b & 0x08 != 0 {
        m.push(msg!("cotapi.s3.avance"));
    }
    if b & 0x10 != 0 {
        m.push(msg!("cotapi.s3.neutre"));
    }
    ou(m, msg!("cotapi.s3.aucune"))
}

pub fn decoder_s4(c: char) -> Vec<Message> {
    let b = bits(c);
    let mut m = Vec::new();
    if b & 0x08 != 0 {
        m.push(msg!("cotapi.s4.auto"));
    }
    if b & 0x04 != 0 {
        m.push(msg!("cotapi.s4.local"));
    }
    if b & 0x02 != 0 {
        m.push(msg!("cotapi.s4.neutre"));
    }
    if b & 0x01 != 0 {
        m.push(msg!("cotapi.s4.balayage"));
    }
    ou(m, msg!("cotapi.s4.init"))
}

/// Décodeur d'une question S0-S4 (None pour les autres questions).
pub fn decodeur(question: &str) -> Option<fn(char) -> Vec<Message>> {
    match question {
        "S0" => Some(decoder_s0),
        "S1" => Some(decoder_s1),
        "S2" => Some(decoder_s2),
        "S3" => Some(decoder_s3),
        "S4" => Some(decoder_s4),
        _ => None,
    }
}

/// Lignes d'une relecture R1-R4 (une par face). Certaines versions préfixent
/// la réponse par la question (« R2... ») : le préfixe est retiré.
pub fn lignes_readback(rep: &str, question: &str) -> Vec<String> {
    lignes_readback_de(NB_MODULES, rep, question)
}

/// [`lignes_readback`] pour un tableau de `modules` modules.
pub fn lignes_readback_de(modules: usize, rep: &str, question: &str) -> Vec<String> {
    let mut lignes: Vec<String> = rep.replace('\r', "").split('\n').map(str::to_owned).collect();
    while lignes.last().is_some_and(String::is_empty) {
        lignes.pop();
    }
    if let Some(l) = lignes.first_mut() {
        if l.starts_with(question) && l.chars().count() == modules + 2 {
            *l = l.chars().skip(2).collect();
        }
    }
    lignes
}

/// Contrôle de forme d'une réponse (doc. 0100.054.03 §3.2.3) :
/// S0..S4 -> « Sx? » avec ? entre '@' et '_' ;
/// R1..R4 -> 1 ou 2 lignes (faces) de même longueur (= `longueur` si connue) :
///           un octet perdu se voit ainsi sur les deux ;
///           R1 en 0/1/2, R4 en 0 2 4 6 8 @ B D F H, R2/R3 en caractères
///           imprimables 0x20-0x7E (le contrôleur ne rend pas toujours le code
///           envoyé : un code inattendu est montré, pas refusé) ;
/// N0     -> « Nxxx ».
pub fn reponse_valide(question: &str, rep: &str, longueur: Option<usize>) -> bool {
    reponse_valide_de(NB_MODULES, true, question, rep, longueur)
}

/// [`reponse_valide`] pour un tableau de `modules` modules. `une_face` : le
/// contenu de la deuxième ligne ne compte pas (`Panneau::une_face`).
pub fn reponse_valide_de(modules: usize, une_face: bool, question: &str, rep: &str, longueur: Option<usize>) -> bool {
    match question.chars().next() {
        Some('S') => {
            let c: Vec<char> = rep.chars().collect();
            c.len() == 3 && rep.starts_with(question) && ('\u{40}'..='\u{5F}').contains(&c[2])
        }
        Some('R') => {
            let lignes = lignes_readback_de(modules, rep, question);
            if !(1..=2).contains(&lignes.len()) {
                return false;
            }
            let n = longueur.unwrap_or_else(|| lignes[0].chars().count());
            if !(1..=80).contains(&n) || lignes.iter().any(|l| l.chars().count() != n) {
                return false;
            }
            let permis = match question {
                "R1" => Some("012"),
                "R4" => Some("02468@BDFH"),
                _ => None,
            };
            let lues = if une_face { &lignes[..1] } else { &lignes[..] };
            lues.iter().flat_map(|l| l.chars()).all(|c| match permis {
                Some(p) => p.contains(c),
                None => ('\u{20}'..='\u{7E}').contains(&c),
            })
        }
        _ if question == "N0" => rep.chars().count() == 4 && rep.starts_with('N'),
        _ => !rep.is_empty(),
    }
}

/// Caractère d'état d'une réponse « S0@ » (ou « @ »).
pub fn caractere_status(rep: &str, question: &str) -> Option<char> {
    if rep.starts_with(question) {
        rep.chars().nth(2)
    } else {
        rep.chars().next()
    }
}

/// « M2S0S1R4 » -> [S0, S1, R4] (seules les questions ont une réponse).
pub fn decouper_questions(questions: &str) -> Vec<String> {
    let c: Vec<char> = questions.chars().collect();
    c.chunks(2)
        .filter(|p| matches!(p[0], 'S' | 'R' | 'N'))
        .map(|p| p.iter().collect())
        .collect()
}

/// Codes R2 de Sierre décrits module par module.
pub fn decrire_r2(lignes: &[String]) -> Vec<Message> {
    decrire_r2_de(Panneau::sierre(), &lignes[..lignes.len().min(1)], "R2")
}

/// Codes R2 ou R3, tels que `Panneau::lignes_relues` les donne.
fn decrire_r2_de(panneau: &Panneau, lignes: &[String], question: &str) -> Vec<Message> {
    let modules = panneau.modules.len();
    let absent = tables().absent;
    let mut out = Vec::new();
    for (n, ligne) in lignes.iter().enumerate() {
        out.push(if panneau.une_face() {
            msg!("cotapi.r2.codes", codes = ligne)
        } else {
            msg!("cotapi.r2.face", face = (n + 1).to_string(), codes = ligne)
        });
        if !ligne.is_empty() && ligne.chars().all(|c| c == absent) {
            out.push(msg!("cotapi.r2.absents"));
            continue;
        }
        if !ligne.is_empty() && ligne.chars().all(|c| c == tables().non_relu) {
            out.push(if panneau.une_face() { msg!("cotapi.r2.aucun_relu") } else { msg!("cotapi.r2.non_relus") });
            continue;
        }
        let longueur = ligne.chars().count();
        if longueur != modules {
            let (longueur, attendue) = (longueur.to_string(), modules.to_string());
            out.push(if panneau.est_sierre() {
                msg!("cotapi.r2.longueur", longueur = longueur, attendue = attendue)
            } else {
                msg!("cotapi.r2.longueur_panneau", longueur = longueur, attendue = attendue)
            });
            continue;
        }
        for (m, code) in panneau.modules.iter().zip(ligne.chars()) {
            let pos = position_depuis_code(m.positions, code);
            let (pos_txt, txt) = match pos {
                Some(p) => (p.to_string(), panneau.texte_position(m.rang, p as i32)),
                None if code == tables().non_relu && question == "R2" => ("None".to_owned(), msg!("cotapi.module_non_relu").into()),
                None => ("None".to_owned(), msg!("cotapi.code_inconnu").into()),
            };
            out.push(msg!("cotapi.r2.module", module = &m.nom, code = code.to_string(), pos = pos_txt, texte = txt));
        }
    }
    out
}

/// Signification d'un caractère de R4 (table `r4_signif`, textes dans fr.json).
pub fn signification_r4(c: char) -> Param {
    match c {
        '2' => msg!("cotapi.r4.c2").into(),
        '4' => msg!("cotapi.r4.c4").into(),
        '6' => msg!("cotapi.r4.c6").into(),
        '8' => msg!("cotapi.r4.c8").into(),
        '0' => msg!("cotapi.r4.c0").into(),
        'B' => msg!("cotapi.r4.cb").into(),
        'D' => msg!("cotapi.r4.cd").into(),
        'F' => msg!("cotapi.r4.cf").into(),
        'H' => msg!("cotapi.r4.ch").into(),
        '@' => msg!("cotapi.r4.arobase").into(),
        _ => format!("?{c}").into(),
    }
}

/// Codes R2 de Sierre (8 caractères) -> position de chaque module (None : code inconnu).
pub fn positions_depuis_codes(ligne: &str) -> Option<Vec<Option<i32>>> {
    Panneau::sierre().positions_depuis_codes(ligne)
}

/// Réponses du tableau de Sierre décodées en lignes lisibles (journal).
pub fn formater_reponses(questions: &[String], reponses: &[String]) -> Vec<Message> {
    formater_reponses_de(Panneau::sierre(), questions, reponses)
}

/// Même décodage pour un tableau donné. Les textes de Sierre sont ceux du
/// Python ; un autre tableau a les siens, sans le nom de la gare.
pub fn formater_reponses_de(panneau: &Panneau, questions: &[String], reponses: &[String]) -> Vec<Message> {
    let sierre = panneau.est_sierre();
    let mut out = Vec::new();
    if reponses.len() < questions.len() {
        out.push(msg!(
            "cotapi.reponses_manquantes",
            reponses = reponses.len().to_string(),
            questions = questions.len().to_string(),
        ));
    }
    for (q, rep) in questions.iter().zip(reponses) {
        let q = q.as_str();
        if rep.is_empty() {
            out.push(msg!("cotapi.pas_de_reponse_complete", question = q, essais = ESSAIS_QUESTION.to_string()));
            continue;
        }
        if let Some(dec) = decodeur(q) {
            match caractere_status(rep, q) {
                None => out.push(msg!("cotapi.reponse_vide", question = q, reponse = rep)),
                Some(c) => out.push(msg!(
                    "cotapi.status",
                    question = q,
                    caractere = c.to_string(),
                    details = liste(dec(if q == "S0" && panneau.une_face() { sans_ad(c) } else { c }), POINT_VIRGULE),
                )),
            }
            continue;
        }
        match q {
            "R4" => {
                let lignes = panneau.lignes_relues(rep, q);
                out.push(msg!("cotapi.r4.titre"));
                for (n, l) in lignes.iter().enumerate() {
                    let det = liste(l.chars().map(signification_r4).collect::<Vec<Param>>(), VIRGULE);
                    out.push(if panneau.une_face() {
                        msg!("cotapi.r4.codes", codes = l, details = det)
                    } else {
                        msg!("cotapi.r4.face", face = (n + 1).to_string(), codes = l, details = det)
                    });
                }
                let attendu = panneau.r4_attendu();
                if lignes.first().is_some_and(|l| *l != attendu) {
                    out.push(if sierre {
                        msg!("cotapi.r4.attendu", config = attendu)
                    } else {
                        msg!("cotapi.r4.attendu_panneau", config = attendu)
                    });
                }
                if lignes.len() >= 2 {
                    out.push(msg!("cotapi.r4.deux_faces_panneau"));
                } else if lignes.len() == 1 && !panneau.une_face() {
                    out.push(msg!("cotapi.r4.une_face"));
                }
            }
            "R2" => {
                out.push(msg!("cotapi.r2.titre"));
                out.extend(decrire_r2_de(panneau, &panneau.lignes_relues(rep, q), q));
            }
            "R3" => {
                out.push(msg!("cotapi.r3.titre"));
                out.extend(decrire_r2_de(panneau, &panneau.lignes_relues(rep, q), q));
            }
            "R1" => {
                out.push(msg!("cotapi.r1.titre"));
                let lignes = panneau.lignes_relues(rep, q);
                for (n, l) in lignes.iter().enumerate() {
                    out.push(if panneau.une_face() {
                        msg!("cotapi.r1.codes", codes = l)
                    } else {
                        msg!("cotapi.r1.face", face = (n + 1).to_string(), codes = l)
                    });
                }
                if lignes.iter().any(|l| l.contains('2')) {
                    out.push(msg!("cotapi.r1.pas_controlee"));
                }
                let tout = |i: usize, c: char| lignes[i].chars().all(|x| x == c) && !lignes[i].is_empty();
                if lignes.len() == 2 && tout(0, '0') && tout(1, '1') {
                    out.push(msg!("cotapi.r1.face2_absente_panneau"));
                }
            }
            _ => out.push(msg!("cotapi.reponse", question = q, reponse = rep)),
        }
    }
    out
}

/// Problèmes qui empêchent l'affichage, avec l'action à faire.
pub fn alertes_etat(questions: &[String], reponses: &[String]) -> Vec<Message> {
    let mut alertes: Vec<Message> = Vec::new();
    let mut ajouter = |m: Message| {
        if !alertes.contains(&m) {
            alertes.push(m);
        }
    };
    for (q, rep) in questions.iter().zip(reponses) {
        let q = q.as_str();
        if decodeur(q).is_none() {
            continue;
        }
        let Some(c) = caractere_status(rep, q) else { continue };
        let b = bits(c);
        match q {
            "S0" => {
                if b & 0x04 != 0 {
                    ajouter(msg!("cotapi.alerte.test"));
                }
                if b & 0x10 != 0 {
                    ajouter(msg!("cotapi.alerte.transmission"));
                }
            }
            "S1" => {
                if b & 0x01 != 0 {
                    ajouter(msg!("cotapi.alerte.parite"));
                }
                if b & 0x04 != 0 {
                    ajouter(msg!("cotapi.alerte.trame"));
                }
            }
            "S3" => {
                if b & 0x04 != 0 {
                    ajouter(msg!("cotapi.alerte.test"));
                }
                if b & 0x10 != 0 {
                    ajouter(msg!("cotapi.alerte.bleu"));
                }
            }
            "S4" => {
                if b & 0x0C != 0 {
                    ajouter(msg!("cotapi.alerte.test"));
                }
                if b & 0x02 != 0 {
                    ajouter(msg!("cotapi.alerte.bleu"));
                }
            }
            _ => {}
        }
    }
    alertes
}

/// Bits PF (redémarrage) ou TO (mise au neutre) d'un S0 : l'affichage est à renvoyer.
pub fn s0_demande_renvoi(c: char) -> bool {
    bits(c) & 0x03 != 0
}

/// Bit LC d'un S0 : le contrôleur est en mode TEST et ignore le texte.
pub fn s0_mode_test(c: char) -> bool {
    bits(c) & 0x04 != 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tables::champs;

    #[test]
    fn constantes_egales_au_json() {
        let t = tables();
        let c = &t.controle;
        assert_eq!(
            [c.soh, c.stx, c.eot, c.nl, c.home, c.erp, c.dc2, c.dc3, c.code_min, c.code_max],
            [SOH, STX, EOT, NL, HOME, ERP, DC2, DC3, CODE_MIN, CODE_MAX]
        );
        let k = &t.constantes;
        assert_eq!(k.adresse_defaut, ADRESSE_DEFAUT);
        assert_eq!(k.intervalle_renvoi_s, INTERVALLE_RENVOI.as_secs());
        assert_eq!(k.intervalle_maintien_s, INTERVALLE_MAINTIEN.as_secs());
        assert_eq!(k.delai_apres_break_s, DELAI_APRES_BREAK.as_secs_f64());
        assert_eq!(k.essais_question, ESSAIS_QUESTION);
        assert_eq!(k.pause_commandes_s, PAUSE_COMMANDES.as_secs_f64());
        assert_eq!(k.fifo_emission, FIFO_EMISSION);
        assert_eq!(champs().len(), NB_MODULES);
    }

    #[test]
    fn exemple_14_32_lausanne() {
        let face = codes_face(&[14, position_minute(32).unwrap(), 39, 61, 61, 61, 61, 26]).unwrap();
        let trame = message_affichage(20, &[&face]).unwrap();
        assert_eq!(hexa(&trame), "01 12 30 32 30 02 0C 4F 22 20 20 20 20 20 3B 04");
        assert_eq!(lisible(&trame), "<SOH><DC2>020<STX><ERP>O\"<_><_><_><_><_>;<EOT>");
    }
}
