//! Bus des modules simulé (modules « nouvelle génération », d'après le
//! protocole documenté), repris de `BusSimule` (test_fia_modules.py).

use std::collections::{BTreeMap, BTreeSet};

use super::Appareil;
use crate::bus_modules::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleSimule {
    pub position: u8,
    /// Type renvoyé par DD (1 = 40 palettes, 2 = 62).
    pub type_module: u8,
    pub serie: [u8; 4],
    /// Impulsions moteur reçues (C7).
    pub impulsions: u32,
    /// Panne simulée : le module ignore l'écriture du type et de l'adresse.
    pub ecriture_refusee: bool,
    /// Table de calibration écrite (sinon : 15 impulsions par palette).
    pub calibration: BTreeMap<u8, u16>,
    pub table_ouverte: bool,
    /// Cavalier « Jumper Test » posé : répond à 000, ceci est sa vraie adresse.
    pub cavalier: Option<u8>,
    /// Panne simulée : le module répond, mais la palette ne bouge pas.
    pub bloque: bool,
}

impl ModuleSimule {
    pub fn new(position: u8, type_module: u8, serie: [u8; 4]) -> Self {
        ModuleSimule {
            position,
            type_module,
            serie,
            impulsions: 0,
            ecriture_refusee: false,
            calibration: BTreeMap::new(),
            table_ouverte: false,
            cavalier: None,
            bloque: false,
        }
    }
}

#[derive(Default)]
pub struct Bus {
    pub modules: BTreeMap<u8, ModuleSimule>,
    /// Écho local de l'adaptateur RS485 2 fils, précédé de l'octet nul du BREAK.
    pub echo: bool,
    /// Trames reçues (FF cmd adr [val]).
    pub trames: Vec<Vec<u8>>,
    calibration: BTreeSet<u8>,
    tampon: Vec<u8>,
}

/// Commandes suivies d'une valeur.
fn avec_valeur(commande: u8) -> bool {
    matches!(commande, ALLER | CALIB_VALIDER | CHANGER_ADRESSE)
}

impl Bus {
    pub fn new(modules: impl IntoIterator<Item = (u8, ModuleSimule)>) -> Self {
        Bus { modules: modules.into_iter().collect(), ..Bus::default() }
    }

    fn traiter(&mut self, commande: u8, adresse: u8, valeur: Option<u8>) -> Vec<u8> {
        let Some(m) = self.modules.get_mut(&adresse) else { return Vec::new() };
        // un type large (42) a autant de palettes que le type simple (02)
        let nb = u16::from(crate::calibration::palettes(m.type_module).unwrap_or(40));
        let v = valeur.unwrap_or(0);
        match commande {
            LIRE_POSITION => return vec![m.position],
            LIRE_TYPE => return vec![m.type_module],
            LIRE_SERIE => return m.serie.to_vec(),
            LIRE_VERSION => return vec![0x01, 0x07],
            LIRE_ETAT => return vec![0],
            ALLER | PAS | ZERO if m.bloque => {}
            ALLER => m.position = (v as u16 % nb) as u8,
            PAS => m.position = ((m.position as u16 + 1) % nb) as u8,
            ZERO => m.position = 0,
            IMPULSION => m.impulsions += 1,
            CHANGER_ADRESSE => {
                if let Some(m) = self.modules.remove(&adresse) {
                    self.modules.insert(v, m);
                }
            }
            CALIB_DEBUT => {
                self.calibration.insert(adresse);
            }
            CALIB_VALIDER if self.calibration.remove(&adresse) => m.position = v,
            _ => {}
        }
        Vec::new()
    }
}

impl Appareil for Bus {
    fn recevoir(&mut self, octets: &[u8]) -> Vec<u8> {
        let mut sortie = Vec::new();
        if self.echo {
            sortie.push(0);
            sortie.extend_from_slice(octets);
        }
        self.tampon.extend_from_slice(octets);
        loop {
            let Some(i) = self.tampon.iter().position(|&b| b == DEBUT) else {
                self.tampon.clear();
                break;
            };
            if self.tampon.len() < i + 3 {
                self.tampon.drain(..i);
                break;
            }
            let (commande, adresse) = (self.tampon[i + 1], self.tampon[i + 2]);
            let n = if avec_valeur(commande) { 4 } else { 3 };
            if self.tampon.len() < i + n {
                break;
            }
            let valeur = (n == 4).then(|| self.tampon[i + 3]);
            let t: Vec<u8> = self.tampon.drain(..i + n).skip(i).collect();
            self.trames.push(t);
            sortie.extend(self.traiter(commande, adresse, valeur));
        }
        sortie
    }
}
