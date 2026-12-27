//! Programmation DIRECTE des modules à palettes (« Schaltwerke ») sur le bus
//! RS485 du tableau, sans le contrôleur COTAP-I : ce que fait Palinc_Test en
//! mode « No Cotapi ». Portage de fia_modules.py.
//!
//! Branchement : adaptateur USB-RS485 (A/B) sur le bornier B8
//! « Schaltwerk-Daten », carte contrôleur RETIRÉE, 30 V en service.
//!
//! ```text
//! <BREAK> FF <commande> <adresse> [<valeur>]        19200 bauds 8N2
//! écriture : C0 aller, C5 zéro, C6 un pas, C7 une impulsion moteur,
//!            CB valider la calibration (WIN), CC démarrer la calibration,
//!            CE changer l'adresse
//! lecture  : D0 position (1 octet), D1 état (1), D4 version (2),
//!            DD type (1), DF numéro de série (4)
//! ```
//! Un module neuf a l'adresse 255.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crate::horloge::Horloge;
use crate::message::{Message, Param};
use crate::msg;
use crate::port::{PiloteRts, Port};
use crate::tables::tables;
use crate::Journal;

pub const DEBUT: u8 = 0xFF;
pub const ALLER: u8 = 0xC0;
pub const ZERO: u8 = 0xC5;
pub const PAS: u8 = 0xC6;
pub const IMPULSION: u8 = 0xC7;
/// WIN : la palette actuelle reçoit le numéro donné.
pub const CALIB_VALIDER: u8 = 0xCB;
/// CALB.
pub const CALIB_DEBUT: u8 = 0xCC;
pub const CHANGER_ADRESSE: u8 = 0xCE;
pub const LIRE_POSITION: u8 = 0xD0;
pub const LIRE_ETAT: u8 = 0xD1;
pub const LIRE_VERSION: u8 = 0xD4;
pub const LIRE_TYPE: u8 = 0xDD;
pub const LIRE_SERIE: u8 = 0xDF;
pub const ADRESSE_NEUVE: u8 = 255;

/// Durée du BREAK de début de trame.
const DUREE_BREAK: Duration = Duration::from_millis(50);
/// Attente d'une réponse (timeout=0.15).
pub const DELAI_REPONSE: Duration = Duration::from_millis(150);
/// Lecture élémentaire (pyserial : timeout=0.02).
const LECTURE: Duration = Duration::from_millis(20);
const APRES_OUVERTURE: Duration = Duration::from_millis(50);

/// Octets de réponse attendus d'une commande de lecture.
pub fn longueur_reponse(commande: u8) -> Option<usize> {
    tables().bus.longueur_reponse.get(&commande.to_string()).copied()
}

/// Type lu (DD) -> nombre de palettes (1 -> 40, 2 -> 62).
pub fn nb_palettes(type_module: u8) -> Option<u32> {
    tables().bus.types.get(&type_module.to_string()).copied()
}

pub fn trame(commande: u8, adresse: u8, valeur: Option<u8>) -> Vec<u8> {
    let mut t = vec![DEBUT, commande, adresse];
    t.extend(valeur);
    t
}

/// Un adaptateur RS485 2 fils renvoie souvent ce qu'il émet (écho local),
/// parfois précédé d'un octet nul dû au BREAK. On retire cet écho s'il est là.
pub fn retirer_echo<'a>(recu: &'a [u8], envoye: &[u8]) -> &'a [u8] {
    if envoye.is_empty() {
        return recu;
    }
    let debut = recu.iter().position(|&b| b != 0).unwrap_or(recu.len());
    let sans_nuls = &recu[debut..];
    if sans_nuls.starts_with(envoye) {
        return &sans_nuls[envoye.len()..];
    }
    // début d'écho reçu, pas encore complet : rien d'exploitable pour l'instant
    // (les réponses utiles ne commencent jamais par FF : positions < 80)
    if !sans_nuls.is_empty() && sans_nuls.len() < envoye.len() && envoye.starts_with(sans_nuls) {
        return &[];
    }
    recu
}

pub fn decrire_type(t: Option<u8>) -> Param {
    match t {
        None => "?".into(),
        Some(t) => match nb_palettes(t) {
            Some(n) => msg!("bus.type", numero = t.to_string(), palettes = n.to_string()).into(),
            None => msg!("bus.type_inconnu", numero = t.to_string()).into(),
        },
    }
}

fn hexa(octets: &[u8]) -> String {
    octets.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}

/// Numéro de série en octets, avec sa valeur (poids faible d'abord : hypothèse).
pub fn format_serie(s: Option<&[u8]>) -> String {
    match s {
        Some(s) if !s.is_empty() => format!("{}  (= {})", hexa(s), valeur_petit_boutiste(s)),
        _ => "?".into(),
    }
}

pub fn format_version(v: Option<&[u8]>) -> String {
    match v {
        Some(v) if !v.is_empty() => hexa(v),
        _ => "?".into(),
    }
}

/// Numéro de série en décimal, comme Palinc l'affiche.
pub fn serie_decimale(s: Option<&[u8]>) -> String {
    match s {
        Some(s) if !s.is_empty() => valeur_petit_boutiste(s).to_string(),
        _ => String::new(),
    }
}

fn valeur_petit_boutiste(s: &[u8]) -> u128 {
    s.iter().rev().fold(0u128, |v, &b| (v << 8) | b as u128)
}

/// Ce qu'on sait d'un module (lectures DD, D0, DF, D4).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InfosModule {
    pub adresse: u8,
    pub type_module: Option<u8>,
    pub position: Option<u8>,
    pub serie: Option<Vec<u8>>,
    pub version: Option<Vec<u8>>,
}

impl InfosModule {
    pub fn repond(&self) -> bool {
        self.position.is_some() || self.type_module.is_some()
    }
}

/// Liaison série avec les modules à palettes (semi-duplex).
pub struct BusModules {
    port: Box<dyn Port>,
    horloge: Arc<dyn Horloge>,
    pub timeout: Duration,
    verbeux: Arc<AtomicBool>,
    journal: Journal,
    rts: PiloteRts,
    break_indisponible: bool,
    /// Verrou des écritures en mémoire (CB, CC, CE) : le service le met pour
    /// tout tableau autre que Sierre.
    pub ecritures: bool,
}

fn faire_break(port: &mut dyn Port, horloge: &dyn Horloge) -> io::Result<()> {
    port.break_ligne(true)?;
    horloge.attendre(DUREE_BREAK);
    port.break_ligne(false)
}

impl BusModules {
    /// `rts_emission` : RTS levé seulement pendant l'émission (sens d'un
    /// convertisseur RS232-RS485 à commande RTS, comme Palinc_Test sans COTAPI).
    pub fn new(
        mut port: Box<dyn Port>,
        horloge: Arc<dyn Horloge>,
        verbeux: Arc<AtomicBool>,
        journal: Journal,
        rts_emission: bool,
    ) -> io::Result<BusModules> {
        let detail = verbeux.load(Ordering::Relaxed).then_some(&journal);
        let rts = PiloteRts::installer(&mut *port, rts_emission, 2, detail);
        horloge.attendre(APRES_OUVERTURE);
        port.vider_entree()?;
        Ok(BusModules { port, horloge, timeout: DELAI_REPONSE, verbeux, journal, rts, break_indisponible: false, ecritures: true })
    }

    pub fn nom_port(&self) -> String {
        self.port.nom()
    }

    fn detail(&self, m: Message) {
        if self.verbeux.load(Ordering::Relaxed) {
            (self.journal)(m);
        }
    }

    pub fn envoyer(&mut self, data: &[u8]) -> io::Result<()> {
        self.port.vider_entree()?;
        self.detail(msg!("bus.envoi", octets = hexa(data)));
        let horloge = Arc::clone(&self.horloge);
        let sans_break = self.break_indisponible;
        let mut echec_break = None;
        self.rts.emettre(&mut *self.port, &*horloge, |p| {
            if !sans_break {
                echec_break = faire_break(p, &*horloge).err();
            }
            p.ecrire(data)
        })?;
        if let Some(e) = echec_break {
            // port virtuel : pas de BREAK possible ; signalé une fois
            self.break_indisponible = true;
            (self.journal)(msg!("bus.break_indisponible", erreur = e.to_string()));
        }
        Ok(())
    }

    fn lire(&mut self, envoye: &[u8], n: usize) -> io::Result<Option<Vec<u8>>> {
        let fin = self.horloge.maintenant() + self.timeout;
        let mut buf = Vec::new();
        while self.horloge.maintenant() < fin {
            buf.extend(self.port.lire(LECTURE)?);
            let utile = retirer_echo(&buf, envoye);
            if utile.len() >= n {
                let r = utile[..n].to_vec();
                self.detail(msg!("bus.reception", octets = hexa(&r)));
                return Ok(Some(r));
            }
        }
        self.detail(if buf.is_empty() {
            msg!("octets.reception", trame = msg!("octets.rien"))
        } else {
            msg!("bus.incomplet", octets = hexa(&buf))
        });
        Ok(None)
    }

    /// Commande d'écriture (pas de réponse) ; l'écho éventuel est jeté.
    pub fn commande(&mut self, commande: u8, adresse: u8, valeur: Option<u8>) -> io::Result<()> {
        if !self.ecritures && matches!(commande, CALIB_VALIDER..=CHANGER_ADRESSE) {
            return Err(crate::liaison::erreur_protocole(msg!("panneau.ecriture_bloquee")));
        }
        let t = trame(commande, adresse, valeur);
        self.envoyer(&t)?;
        let bauds = self.port.format().bauds.max(1) as f64;
        self.horloge.attendre(Duration::from_secs_f64(t.len() as f64 * 11.0 / bauds + 0.01));
        self.port.vider_entree()
    }

    /// Commande de lecture : réponse de la longueur attendue, ou None.
    pub fn lecture(&mut self, commande: u8, adresse: u8) -> io::Result<Option<Vec<u8>>> {
        let n = longueur_reponse(commande)
            .ok_or_else(|| crate::liaison::erreur_protocole(msg!("bus.sans_reponse", commande = format!("{commande:02X}"))))?;
        let t = trame(commande, adresse, None);
        self.envoyer(&t)?;
        self.lire(&t, n)
    }

    pub fn position(&mut self, adresse: u8) -> io::Result<Option<u8>> {
        Ok(self.lecture(LIRE_POSITION, adresse)?.map(|r| r[0]))
    }

    pub fn type_module(&mut self, adresse: u8) -> io::Result<Option<u8>> {
        Ok(self.lecture(LIRE_TYPE, adresse)?.map(|r| r[0]))
    }

    pub fn serie(&mut self, adresse: u8) -> io::Result<Option<Vec<u8>>> {
        self.lecture(LIRE_SERIE, adresse)
    }

    pub fn version(&mut self, adresse: u8) -> io::Result<Option<Vec<u8>>> {
        self.lecture(LIRE_VERSION, adresse)
    }

    pub fn etat(&mut self, adresse: u8) -> io::Result<Option<u8>> {
        Ok(self.lecture(LIRE_ETAT, adresse)?.map(|r| r[0]))
    }

    pub fn aller(&mut self, adresse: u8, position: u8) -> io::Result<()> {
        self.commande(ALLER, adresse, Some(position))
    }

    pub fn pas(&mut self, adresse: u8) -> io::Result<()> {
        self.commande(PAS, adresse, None)
    }

    pub fn impulsion(&mut self, adresse: u8) -> io::Result<()> {
        self.commande(IMPULSION, adresse, None)
    }

    pub fn zero(&mut self, adresse: u8) -> io::Result<()> {
        self.commande(ZERO, adresse, None)
    }

    pub fn changer_adresse(&mut self, ancienne: u8, nouvelle: u8) -> io::Result<()> {
        self.commande(CHANGER_ADRESSE, ancienne, Some(nouvelle))
    }

    pub fn calibration_debut(&mut self, adresse: u8) -> io::Result<()> {
        self.commande(CALIB_DEBUT, adresse, None)
    }

    pub fn calibration_valider(&mut self, adresse: u8, position: u8) -> io::Result<()> {
        self.commande(CALIB_VALIDER, adresse, Some(position))
    }

    pub fn infos(&mut self, adresse: u8) -> io::Result<InfosModule> {
        Ok(InfosModule {
            adresse,
            type_module: self.type_module(adresse)?,
            position: self.position(adresse)?,
            serie: self.serie(adresse)?,
            version: self.version(adresse)?,
        })
    }

    /// Interroge chaque adresse (lecture de la position) -> [(adresse, position, type)].
    pub fn chercher(
        &mut self,
        debut: u8,
        fin: u8,
        arret: &dyn Fn() -> bool,
        progression: &mut dyn FnMut(u8),
    ) -> io::Result<Vec<(u8, u8, Option<u8>)>> {
        let mut trouves = Vec::new();
        for a in debut..=fin {
            if arret() {
                break;
            }
            progression(a);
            if let Some(pos) = self.position(a)? {
                trouves.push((a, pos, self.type_module(a)?));
            }
        }
        Ok(trouves)
    }

    /// Attente entre deux étapes (changement d'adresse, calibration).
    pub fn attendre(&self, duree: Duration) {
        self.horloge.attendre(duree);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constantes_egales_au_json() {
        let b = &tables().bus;
        assert_eq!(
            [b.debut, b.aller, b.zero, b.pas, b.impulsion, b.calib_valider, b.calib_debut],
            [DEBUT, ALLER, ZERO, PAS, IMPULSION, CALIB_VALIDER, CALIB_DEBUT]
        );
        assert_eq!(
            [b.changer_adresse, b.lire_position, b.lire_etat, b.lire_version, b.lire_type, b.lire_serie],
            [CHANGER_ADRESSE, LIRE_POSITION, LIRE_ETAT, LIRE_VERSION, LIRE_TYPE, LIRE_SERIE]
        );
        assert_eq!(b.adresse_neuve, ADRESSE_NEUVE);
        assert_eq!(longueur_reponse(LIRE_SERIE), Some(4));
        assert_eq!(longueur_reponse(ALLER), None);
    }
}
