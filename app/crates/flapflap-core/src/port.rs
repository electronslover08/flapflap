//! Port série : trait commun au vrai port (crate `serialport`) et aux
//! simulateurs en mémoire, format de la liaison, pilotage de RTS.
//!
//! Faits vérifiés dans la source de serialport 4.10.1 (Windows) :
//! - `write_request_to_send` / `write_data_terminal_ready` -> EscapeCommFunction ;
//! - `set_break` / `clear_break` -> SetCommBreak / ClearCommBreak ;
//! - à l'ouverture sans contrôle de flux, RTS et DTR sont BAS (pyserial lève
//!   RTS) : `PiloteRts::installer` les règle juste après l'ouverture ;
//! - `flush` -> FlushFileBuffers ; la lecture rend la main dès qu'un octet est
//!   là, sinon `TimedOut` après le délai ; ce délai sert aussi à l'écriture.

use serde::Serialize;
use std::io::{self, Read, Write};
use std::time::{Duration, Instant};

use crate::horloge::Horloge;
use crate::Journal;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parite {
    Aucune,
    Paire,
    Impaire,
}

/// Vitesse et format d'une liaison (« 9600 7E1 »).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    pub bauds: u32,
    pub bits: u8,
    pub parite: Parite,
    pub stop: u8,
}

impl Format {
    /// « 7E1 », « 8N2 »... ; `exemple` complète le message d'erreur.
    pub fn lire(bauds: u32, texte: &str, exemple: &str) -> Result<Format, crate::message::Message> {
        let erreur = || crate::msg!("port.format_attendu", exemple = exemple);
        let t: Vec<char> = texte.to_uppercase().chars().collect();
        if t.len() != 3 || bauds == 0 {
            return Err(erreur());
        }
        let bits = match t[0] {
            '7' => 7,
            '8' => 8,
            _ => return Err(erreur()),
        };
        let parite = match t[1] {
            'E' => Parite::Paire,
            'O' => Parite::Impaire,
            'N' => Parite::Aucune,
            _ => return Err(erreur()),
        };
        let stop = match t[2] {
            '1' => 1,
            '2' => 2,
            _ => return Err(erreur()),
        };
        Ok(Format { bauds, bits, parite, stop })
    }

    /// « 7E1 ».
    pub fn texte(&self) -> String {
        let p = match self.parite {
            Parite::Aucune => 'N',
            Parite::Paire => 'E',
            Parite::Impaire => 'O',
        };
        format!("{}{p}{}", self.bits, self.stop)
    }

    /// Durée d'un caractère sur la ligne (start + données + parité + stop).
    pub fn duree_caractere(&self) -> Duration {
        let bits = 1 + self.bits as u32 + u32::from(self.parite != Parite::Aucune) + self.stop as u32;
        Duration::from_secs_f64(bits as f64 / self.bauds as f64)
    }
}

/// Port série vu par les protocoles.
pub trait Port: Send {
    fn nom(&self) -> String;
    fn format(&self) -> Format;
    fn ecrire(&mut self, octets: &[u8]) -> io::Result<()>;
    /// Octets disponibles ; attend au plus `delai` le premier (vide si rien).
    fn lire(&mut self, delai: Duration) -> io::Result<Vec<u8>>;
    fn vider_entree(&mut self) -> io::Result<()>;
    /// Attend que tous les octets écrits soient partis sur la ligne.
    fn attendre_emission(&mut self) -> io::Result<()>;
    fn rts(&mut self, niveau: bool) -> io::Result<()>;
    fn dtr(&mut self, niveau: bool) -> io::Result<()>;
    /// Condition BREAK (ligne à l'état bas) établie ou relâchée.
    fn break_ligne(&mut self, actif: bool) -> io::Result<()>;
}

/// RTS levé uniquement pendant l'émission, comme Palinc_Test (repris de
/// `PiloteRTS`, fia_flapflap.py).
///
/// Câble PC-COTAP-I (doc. 3380.525.03 §12) : RTS du PC -> CTS du COTAP-I ;
/// Palinc_Test lève RTS avant d'émettre puis le rabaisse. Même principe pour
/// le sens d'un convertisseur RS232-RS485 ou d'un adaptateur RS485 à commande
/// RTS ; sans effet sur un adaptateur à commutation automatique.
pub struct PiloteRts {
    actif: bool,
    disponible: bool,
    /// Caractères laissés sortir après la fin d'émission avant de rabaisser
    /// RTS : 16 (FIFO pleine) côté COTAP-I, 2 sur le bus RS485 semi-duplex.
    attente_car: u32,
}

/// Le récepteur a le temps de basculer après la montée de RTS.
const BASCULE_RTS: Duration = Duration::from_millis(2);

impl PiloteRts {
    /// DTR levé ; RTS au repos : bas si piloté, sinon levé en permanence.
    pub fn installer(port: &mut dyn Port, actif: bool, attente_car: u32, journal: Option<&Journal>) -> Self {
        let disponible = match port.dtr(true).and_then(|_| port.rts(!actif)) {
            Ok(()) => true,
            Err(e) => {
                if let Some(j) = journal {
                    j(crate::msg!("port.rts_indisponible", erreur = e.to_string()));
                }
                false
            }
        };
        PiloteRts { actif, disponible, attente_car }
    }

    /// Exécute `envoi`, RTS levé autour si le pilotage est actif.
    pub fn emettre(
        &self,
        port: &mut dyn Port,
        horloge: &dyn Horloge,
        envoi: impl FnOnce(&mut dyn Port) -> io::Result<()>,
    ) -> io::Result<()> {
        let pilote = self.actif && self.disponible;
        if pilote {
            port.rts(true)?;
            horloge.attendre(BASCULE_RTS);
        }
        let resultat = envoi(port);
        let fin = port.attendre_emission();
        if pilote {
            horloge.attendre(port.format().duree_caractere() * self.attente_car);
            port.rts(false)?;
        }
        resultat.and(fin)
    }
}

/// Un port présent sur le PC.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct InfoPort {
    pub nom: String,
    /// Nom Windows de l'appareil USB (« USB-SERIAL CH340 (COM5) »), sinon le
    /// nom du port (texte) ; port simulé : un message.
    pub description: crate::message::Param,
}

pub fn lister_ports() -> Result<Vec<InfoPort>, String> {
    let ports = serialport::available_ports().map_err(|e| e.to_string())?;
    let mut liste: Vec<InfoPort> = ports
        .into_iter()
        .map(|p| {
            let description = match p.port_type {
                serialport::SerialPortType::UsbPort(u) => u.product.unwrap_or_else(|| p.port_name.clone()),
                _ => p.port_name.clone(),
            };
            InfoPort { nom: p.port_name, description: description.into() }
        })
        .collect();
    liste.sort_by(|a, b| (a.nom.len(), &a.nom).cmp(&(b.nom.len(), &b.nom)));
    liste.dedup_by(|a, b| a.nom == b.nom);
    Ok(liste)
}

/// Délai d'écriture (pyserial : write_timeout=2).
const DELAI_ECRITURE: Duration = Duration::from_secs(2);

/// Le vrai port série.
pub struct PortSerie {
    port: Box<dyn serialport::SerialPort>,
    nom: String,
    format: Format,
    delai: Duration,
}

impl PortSerie {
    pub fn ouvrir(nom: &str, format: Format) -> Result<PortSerie, String> {
        let bits = if format.bits == 7 { serialport::DataBits::Seven } else { serialport::DataBits::Eight };
        let parite = match format.parite {
            Parite::Aucune => serialport::Parity::None,
            Parite::Paire => serialport::Parity::Even,
            Parite::Impaire => serialport::Parity::Odd,
        };
        let stop = if format.stop == 2 { serialport::StopBits::Two } else { serialport::StopBits::One };
        let delai = Duration::from_millis(50);
        let port = serialport::new(nom, format.bauds)
            .data_bits(bits)
            .parity(parite)
            .stop_bits(stop)
            .flow_control(serialport::FlowControl::None)
            .timeout(delai)
            .dtr_on_open(true)
            .open()
            .map_err(|e| e.to_string())?;
        Ok(PortSerie { port, nom: nom.to_owned(), format, delai })
    }

    fn regler_delai(&mut self, delai: Duration) -> io::Result<()> {
        // délai nul : comportement de COMMTIMEOUTS non documenté avec ce réglage
        let delai = delai.max(Duration::from_millis(1));
        if delai != self.delai {
            self.port.set_timeout(delai)?;
            self.delai = delai;
        }
        Ok(())
    }
}

impl Port for PortSerie {
    fn nom(&self) -> String {
        self.nom.clone()
    }

    fn format(&self) -> Format {
        self.format
    }

    fn ecrire(&mut self, octets: &[u8]) -> io::Result<()> {
        self.regler_delai(DELAI_ECRITURE)?;
        self.port.write_all(octets)
    }

    fn lire(&mut self, delai: Duration) -> io::Result<Vec<u8>> {
        self.regler_delai(delai)?;
        let mut tampon = [0u8; 256];
        match self.port.read(&mut tampon) {
            Ok(n) => Ok(tampon[..n].to_vec()),
            Err(e) if e.kind() == io::ErrorKind::TimedOut => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    fn vider_entree(&mut self) -> io::Result<()> {
        Ok(self.port.clear(serialport::ClearBuffer::Input)?)
    }

    fn attendre_emission(&mut self) -> io::Result<()> {
        self.port.flush()?;
        // FlushFileBuffers suffit avec la plupart des pilotes ; on vérifie la
        // file d'émission du pilote (pyserial : boucle sur out_waiting).
        let debut = Instant::now();
        while self.port.bytes_to_write()? > 0 && debut.elapsed() < DELAI_ECRITURE {
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(())
    }

    fn rts(&mut self, niveau: bool) -> io::Result<()> {
        Ok(self.port.write_request_to_send(niveau)?)
    }

    fn dtr(&mut self, niveau: bool) -> io::Result<()> {
        Ok(self.port.write_data_terminal_ready(niveau)?)
    }

    fn break_ligne(&mut self, actif: bool) -> io::Result<()> {
        if actif {
            self.port.set_break()?;
        } else {
            self.port.clear_break()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        let f = Format::lire(9600, "7e1", "7E1 ou 8N1").unwrap();
        assert_eq!(f, Format { bauds: 9600, bits: 7, parite: Parite::Paire, stop: 1 });
        assert_eq!(f.texte(), "7E1");
        assert_eq!(f.duree_caractere(), Duration::from_secs_f64(10.0 / 9600.0));
        let b = Format::lire(19200, "8N2", "8N2 ou 8N1").unwrap();
        assert_eq!(b.duree_caractere(), Duration::from_secs_f64(11.0 / 19200.0));
        assert_eq!(Format::lire(19200, "8n2", "").unwrap().texte(), "8N2");
        for faux in ["7E", "9N1", "8X1", "8N3", "7E1 "] {
            assert_eq!(
                Format::lire(9600, faux, "7E1 ou 8N1").unwrap_err().to_string(),
                "format série attendu du type 7E1 ou 8N1"
            );
        }
    }

    /// Vrai pilote série : la liste des ports se lit, un port inexistant est
    /// refusé avec un message (pas de panique).
    #[test]
    fn vrai_port_inexistant() {
        let ports = lister_ports().unwrap();
        assert!(ports.iter().all(|p| !p.nom.is_empty() && !p.description.to_string().is_empty()));
        let f = Format::lire(9600, "7E1", "").unwrap();
        let e = PortSerie::ouvrir("COM_FLAPFLAP_INEXISTANT", f).err().expect("ouverture refusée");
        assert!(!e.is_empty());
    }
}
