//! Contrôleur COTAP-I simulé avec ses modules derrière lui : les messages
//! emballés de Palinc_Test (`04 01 12 nnn 14 "F50" …`) vont au bus simulé, tout
//! le reste au contrôleur simulé. D'après le code de Palinc_Test.

use std::time::Duration;

use super::bus::Bus;
use super::cotapi::Cotapi;
use super::{Appareil, Temoin};
use crate::cotapi::{EOT, NL, SOH, STX};
use crate::modules_cotapi::{
    decoder, emballer, ECRIRE_ADRESSE, ECRIRE_CALIBRATION, ECRIRE_SERIE, ECRIRE_TYPE, LIRE_ADRESSE, LIRE_CALIBRATION,
    LIRE_CONTROLE, LIRE_IMPULSIONS, LIRE_WIN, OUVRIR_TABLE, PALETTE_VISIBLE, TOURNER, TYPE_LARGE,
};
use crate::palinc::positions_par_type;

pub struct CotapiModules {
    pub cotapi: Temoin<Cotapi>,
    pub bus: Temoin<Bus>,
}

impl CotapiModules {
    fn module(&self, trame: &[u8]) -> Vec<u8> {
        let &[debut, commande, adresse, ref valeurs @ ..] = trame else { return Vec::new() };
        let mut bus = self.bus.appareil();
        match commande {
            LIRE_ADRESSE | LIRE_CONTROLE if !bus.modules.contains_key(&adresse) => Vec::new(),
            LIRE_ADRESSE => vec![bus.modules[&adresse].cavalier.unwrap_or(adresse)],
            LIRE_CONTROLE => vec![0],
            LIRE_IMPULSIONS | LIRE_WIN | LIRE_CALIBRATION | TOURNER | PALETTE_VISIBLE | ECRIRE_CALIBRATION | ECRIRE_TYPE
            | ECRIRE_ADRESSE | ECRIRE_SERIE => {
                bus.trames.push(trame.to_vec());
                let Some(m) = bus.modules.get_mut(&adresse) else { return Vec::new() };
                let palettes = positions_par_type(m.type_module & !TYPE_LARGE).and_then(|n| n.parse().ok()).unwrap_or(0u8);
                match (commande, valeurs) {
                    (LIRE_IMPULSIONS, _) => vec![0, m.position],
                    (LIRE_WIN, _) => vec![0],
                    (LIRE_CALIBRATION, &[n]) if n < palettes => {
                        let [haut, bas] = m.calibration.get(&n).copied().unwrap_or(u16::from(n) * 15).to_be_bytes();
                        vec![n, haut, bas]
                    }
                    (PALETTE_VISIBLE, &[OUVRIR_TABLE]) => {
                        m.table_ouverte = true;
                        Vec::new()
                    }
                    // le module repère la palette, puis s'arrête en position 0
                    (PALETTE_VISIBLE, &[n]) if n < palettes && !m.ecriture_refusee => {
                        m.position = 0;
                        vec![0]
                    }
                    (ECRIRE_CALIBRATION, &[n, haut, bas]) if m.table_ouverte && !m.ecriture_refusee => {
                        m.calibration.insert(n, u16::from_be_bytes([haut, bas]));
                        Vec::new()
                    }
                    (ECRIRE_SERIE, &[a, b, c, d]) if !m.ecriture_refusee => {
                        m.serie = [a, b, c, d];
                        Vec::new()
                    }
                    (ECRIRE_TYPE, &[v]) if !m.ecriture_refusee => {
                        m.type_module = v;
                        Vec::new()
                    }
                    (ECRIRE_ADRESSE, &[v]) if m.cavalier.is_some() => {
                        m.cavalier = Some(v);
                        Vec::new()
                    }
                    (ECRIRE_ADRESSE, &[v]) if !m.ecriture_refusee => {
                        if let Some(m) = bus.modules.remove(&adresse) {
                            bus.modules.insert(v, m);
                        }
                        Vec::new()
                    }
                    _ => Vec::new(),
                }
            }
            _ => {
                // le bus simulé parle la série C0/D0 : mêmes numéros de fonction
                let mut t = vec![debut, commande | 0x40, adresse];
                t.extend(valeurs);
                bus.recevoir(&t)
            }
        }
    }
}

impl Appareil for CotapiModules {
    fn recevoir(&mut self, octets: &[u8]) -> Vec<u8> {
        if !octets.starts_with(&[EOT, SOH]) {
            return self.cotapi.appareil().recevoir(octets);
        }
        let mut sortie = if self.cotapi.appareil().echo { octets.to_vec() } else { Vec::new() };
        let adresse = self.cotapi.appareil().adresse;
        // en-tête attendu pour cette adresse, jusqu'à STX compris
        let modele = emballer(adresse, &[]);
        let n = modele.iter().position(|&b| b == STX).map_or(0, |i| i + 1);
        let corps = octets.strip_prefix(&modele[..n]).and_then(|c| c.strip_suffix(&[NL])).and_then(decoder);
        if let Some(trame) = corps {
            let reponse = self.module(&trame);
            if !reponse.is_empty() {
                sortie.push(0x06);
                sortie.extend(reponse.iter().flat_map(|b| [0x30 + (b >> 4), 0x30 + (b & 0x0F)]));
            }
        }
        sortie
    }

    fn break_recu(&mut self, duree: Duration) {
        self.cotapi.appareil().break_recu(duree);
    }
}
