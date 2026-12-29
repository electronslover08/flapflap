//! Contrôleur COTAP-I simulé (doc. 0100.054.03), repris de `CotapiSimule`
//! (test_fia_flapflap.py) : répond aux questions S0..S4 / R1..R4 et mémorise
//! l'affichage.
//!
//! L'image est écrite à partir d'un curseur qui persiste d'un message à
//! l'autre (§2.3) : seuls HOME, ERP et l'initialisation le ramènent au début
//! (§2.6). Après la dernière palette, les codes vont dans la colonne fictive
//! invisible : c'est ce qui empêchait le 2e affichage sans ERP.

use super::Appareil;
use crate::cotapi::{CR, DC2, DC3, EOT, ERP, HOME, NL, SOH, STX};
use crate::panneau::Panneau;
use std::time::Duration;

pub struct Cotapi {
    pub adresse: u8,
    /// Interrupteur de la carte vers le haut : le bloc STX est ignoré.
    pub test_local: bool,
    /// Écho local d'un adaptateur RS485 2 fils.
    pub echo: bool,
    /// Les `pertes` premières réponses perdent leur dernier caractère utile
    /// (caractère perdu sur la ligne, constaté le 26.10.2026).
    pub pertes: u32,
    /// Messages de questions reçus pour cette adresse.
    pub questions: u32,
    /// Tous les messages reçus (SOH ... EOT), toutes adresses.
    pub recus: Vec<Vec<u8>>,
    pub breaks: u32,
    /// Réponses du vrai tableau de Sierre, relevées le 24.12.2026 : contrôleur
    /// à 2 faces dont la 2e n'a aucun module, code Z rendu & (constaté sur les
    /// modules à 40 palettes seulement).
    pub comme_sierre: bool,
    /// Code rendu par R2 et R3 pour la palette 29 des modules à 62 palettes, à la
    /// place de « > ». Le vrai n'est pas connu : `None`, le code envoyé.
    pub code_29: Option<char>,
    /// Un affichage a été reçu depuis la mise sous tension.
    affichage_recu: bool,
    /// Configuration des modules, telle que R4 la rend (un code par module).
    r4: String,
    memoire: Vec<Vec<u8>>,
    ligne: usize,
    col: usize,
    s0: char,
    tampon: Vec<u8>,
}

impl Cotapi {
    /// Contrôleur de Sierre après mise sous tension (S0 signale le redémarrage, PF).
    pub fn new(adresse: u8, faces: usize) -> Self {
        Self::pour(Panneau::sierre(), adresse, faces)
    }

    /// Contrôleur d'un tableau donné : nombre de modules et configuration R4.
    pub fn pour(panneau: &Panneau, adresse: u8, faces: usize) -> Self {
        let r4 = panneau.r4_attendu();
        Cotapi {
            adresse,
            test_local: false,
            echo: false,
            pertes: 0,
            questions: 0,
            recus: Vec::new(),
            breaks: 0,
            comme_sierre: false,
            code_29: None,
            affichage_recu: false,
            memoire: vec![vec![b' '; r4.len()]; faces],
            r4,
            ligne: 0,
            col: 0,
            s0: 'B',
            tampon: Vec::new(),
        }
    }

    /// Un autre tableau est au bout du câble : R4 rend cette configuration.
    pub fn definir_configuration(&mut self, r4: &str) {
        self.r4 = r4.to_owned();
        let faces = self.memoire.len();
        self.memoire = vec![vec![b' '; r4.len()]; faces];
    }

    fn largeur(&self) -> usize {
        self.r4.len()
    }

    /// Codes mémorisés, une ligne par face.
    pub fn affiche(&self) -> Vec<String> {
        self.memoire.iter().map(|l| String::from_utf8_lossy(l).into_owned()).collect()
    }

    /// Codes mémorisés, tels que R2 et R3 les rendent.
    fn rendus(&self) -> Vec<String> {
        let rendre = |(positions, c): (char, char)| match (positions, c) {
            ('4', 'Z') if self.comme_sierre => '&',
            ('6', '>') => self.code_29.unwrap_or(c),
            _ => c,
        };
        self.affiche().iter().map(|l| self.r4.chars().zip(l.chars()).map(rendre).collect()).collect()
    }

    pub fn definir_affichage(&mut self, lignes: &[&str]) {
        let largeur = self.largeur();
        self.memoire = lignes
            .iter()
            .map(|l| {
                let mut m = vec![b' '; largeur];
                for (d, s) in m.iter_mut().zip(l.bytes()) {
                    *d = s;
                }
                m
            })
            .collect();
    }

    fn ecrire_image(&mut self, octets: &[u8]) {
        let largeur = self.largeur();
        for &b in octets {
            match b {
                HOME => (self.ligne, self.col) = (0, 0),
                ERP => {
                    self.memoire.fill(vec![b' '; largeur]);
                    (self.ligne, self.col) = (0, 0);
                }
                NL => (self.ligne, self.col) = (self.ligne + 1, 0),
                CR => self.col = 0,
                0x20.. => {
                    if self.ligne < self.memoire.len() && self.col < largeur {
                        self.memoire[self.ligne][self.col] = b;
                    }
                    self.col = (self.col + 1).min(largeur); // colonne fictive
                }
                _ => {}
            }
        }
    }

    fn traiter(&mut self, msg: &[u8]) -> Vec<u8> {
        self.recus.push(msg.to_vec());
        let corps = &msg[1..msg.len() - 1];
        let adresse = format!("{:03}", self.adresse);
        if corps.first() != Some(&DC2) || corps.get(1..4) != Some(adresse.as_bytes()) {
            return Vec::new(); // pas pour nous
        }
        let bloc = &corps[4..];
        match bloc.first() {
            Some(&STX) => {
                if !self.test_local {
                    self.ecrire_image(&bloc[1..]);
                    self.affichage_recu = true;
                }
                Vec::new()
            }
            Some(&DC3) => self.repondre(&bloc[1..], &adresse),
            _ => Vec::new(),
        }
    }

    /// R1, R2 et R4 du vrai tableau (None : réponse du simulateur simple).
    fn reponse_sierre(&self, q: &[u8]) -> Option<String> {
        if !self.comme_sierre {
            return None;
        }
        let face1 = self.rendus().swap_remove(0);
        Some(match (q, self.affichage_recu) {
            (b"R1", false) => "22222222\n22222222\n".into(),
            (b"R1", true) => "00000000\n11111111\n".into(),
            (b"R2", false) | (b"R3", _) => format!("{face1}\n        \n"),
            (b"R2", true) => format!("{face1}\n````````\n"),
            (b"R4", _) => "46466666\n46466666\n".into(),
            _ => return None,
        })
    }

    fn repondre(&mut self, q: &[u8], adresse: &str) -> Vec<u8> {
        self.questions += 1;
        let mut reps: Vec<String> = Vec::new();
        for x in q.chunks(2) {
            if let Some(r) = self.reponse_sierre(x) {
                reps.push(r);
                continue;
            }
            let s0 = if self.test_local { 'D' } else { self.s0 };
            match x {
                b"S0" => {
                    reps.push(format!("S0{s0}"));
                    // face 2 absente : AD (« mal positionnée ») reste levé
                    self.s0 = if self.comme_sierre && self.affichage_recu { 'H' } else { '@' };
                }
                b"S1" | b"S2" | b"S3" => reps.push(format!("{}@", String::from_utf8_lossy(x))),
                b"S4" => reps.push("S4A".into()),
                b"R4" => reps.push(vec![self.r4.as_str(); self.memoire.len()].join("\n")),
                b"R2" | b"R3" => reps.push(self.rendus().join("\n")),
                b"R1" => reps.push(vec!["0".repeat(self.largeur()); self.memoire.len()].join("\n")),
                _ => {}
            }
        }
        if reps.is_empty() {
            return Vec::new(); // commandes seules : pas de réponse
        }
        let mut rep = vec![SOH, DC2];
        rep.extend_from_slice(adresse.as_bytes());
        for r in reps {
            rep.push(STX);
            rep.extend_from_slice(r.as_bytes());
        }
        if self.pertes > 0 {
            self.pertes -= 1;
            rep.pop();
        }
        rep.extend_from_slice(&[EOT, EOT]); // fin de réponse, puis EOT de fin d'adressage (§3.2.4)
        rep
    }
}

impl Appareil for Cotapi {
    fn recevoir(&mut self, octets: &[u8]) -> Vec<u8> {
        let mut sortie = if self.echo { octets.to_vec() } else { Vec::new() };
        self.tampon.extend_from_slice(octets);
        while let Some(debut) = self.tampon.iter().position(|&b| b == SOH) {
            let Some(fin) = self.tampon[debut..].iter().position(|&b| b == EOT) else { break };
            let msg: Vec<u8> = self.tampon.drain(..debut + fin + 1).skip(debut).collect();
            sortie.extend(self.traiter(&msg));
        }
        sortie
    }

    /// BREAK : le contrôleur redémarre (curseur au début, PF dans S0).
    fn break_recu(&mut self, _duree: Duration) {
        self.breaks += 1;
        (self.ligne, self.col) = (0, 0);
        self.s0 = 'B';
    }
}
