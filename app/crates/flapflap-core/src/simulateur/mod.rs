//! Matériel simulé en mémoire : contrôleur COTAP-I et bus des modules.
//!
//! `PortSimule` implémente `Port` : ce qui est écrit va à l'appareil simulé,
//! ses réponses sont lues comme sur un vrai port. Le temps passe par une
//! `Horloge` (virtuelle dans les tests, réelle avec `--simulateur`) : une
//! lecture sans donnée attend son délai, une écriture occupe la ligne pendant
//! la durée de ses caractères. Sert aux tests de bout en bout sous Windows
//! (aucun pty nécessaire) et au mode de démonstration de l'application.

pub mod bus;
pub mod cotapi;
pub mod modules_cotapi;

use std::collections::VecDeque;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use crate::horloge::Horloge;
use crate::port::{Format, Port};

/// Appareil branché au bout du port simulé.
pub trait Appareil: Send {
    /// Octets reçus du PC ; renvoie les octets émis vers le PC (écho compris).
    fn recevoir(&mut self, octets: &[u8]) -> Vec<u8>;
    /// Fin d'une condition BREAK de la durée donnée.
    fn break_recu(&mut self, _duree: Duration) {}
}

/// Chronologie des actions sur le port (contrôle de RTS, BREAK...).
#[derive(Clone, Debug, PartialEq)]
pub enum Evenement {
    Dtr(bool),
    Rts(bool),
    Ecriture(Vec<u8>),
    EmissionFinie,
    Break(bool),
}

/// Accès aux coulisses d'un port simulé, gardé par le test.
pub struct Temoin<A> {
    appareil: Arc<Mutex<A>>,
    evenements: Arc<Mutex<Vec<(Duration, Evenement)>>>,
    debranche: Arc<AtomicBool>,
}

impl<A> Clone for Temoin<A> {
    fn clone(&self) -> Self {
        Temoin {
            appareil: Arc::clone(&self.appareil),
            evenements: Arc::clone(&self.evenements),
            debranche: Arc::clone(&self.debranche),
        }
    }
}

fn verrou<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl<A> Temoin<A> {
    /// Appareil partagé par plusieurs ports successifs (reconnexions).
    pub fn new(appareil: A) -> Self {
        Temoin {
            appareil: Arc::new(Mutex::new(appareil)),
            evenements: Arc::new(Mutex::new(Vec::new())),
            debranche: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn appareil(&self) -> MutexGuard<'_, A> {
        verrou(&self.appareil)
    }

    pub fn evenements(&self) -> Vec<(Duration, Evenement)> {
        verrou(&self.evenements).clone()
    }

    /// Simule un adaptateur USB débranché : toute opération échoue.
    pub fn debrancher(&self) {
        self.debranche.store(true, Ordering::Release);
    }
}

pub struct PortSimule<A> {
    nom: String,
    format: Format,
    horloge: Arc<dyn Horloge>,
    entree: VecDeque<u8>,
    fin_emission: Duration,
    debut_break: Option<Duration>,
    temoin: Temoin<A>,
}

impl<A: Appareil> PortSimule<A> {
    pub fn new(nom: &str, appareil: A, format: Format, horloge: Arc<dyn Horloge>) -> Self {
        Self::avec(nom, Temoin::new(appareil), format, horloge)
    }

    /// Port vers un appareil existant (gardé d'une connexion à l'autre).
    pub fn avec(nom: &str, temoin: Temoin<A>, format: Format, horloge: Arc<dyn Horloge>) -> Self {
        PortSimule {
            nom: nom.to_owned(),
            format,
            horloge,
            entree: VecDeque::new(),
            fin_emission: Duration::ZERO,
            debut_break: None,
            temoin,
        }
    }

    pub fn temoin(&self) -> Temoin<A> {
        self.temoin.clone()
    }

    fn noter(&self, e: Evenement) -> io::Result<()> {
        if self.temoin.debranche.load(Ordering::Acquire) {
            return Err(io::Error::new(io::ErrorKind::NotConnected, crate::msg!("simulateur.debranche")));
        }
        verrou(&self.temoin.evenements).push((self.horloge.maintenant(), e));
        Ok(())
    }

    fn verifier(&self) -> io::Result<()> {
        if self.temoin.debranche.load(Ordering::Acquire) {
            return Err(io::Error::new(io::ErrorKind::NotConnected, crate::msg!("simulateur.debranche")));
        }
        Ok(())
    }
}

impl<A: Appareil> Port for PortSimule<A> {
    fn nom(&self) -> String {
        self.nom.clone()
    }

    fn format(&self) -> Format {
        self.format
    }

    fn ecrire(&mut self, octets: &[u8]) -> io::Result<()> {
        self.noter(Evenement::Ecriture(octets.to_vec()))?;
        let debut = self.fin_emission.max(self.horloge.maintenant());
        self.fin_emission = debut + self.format.duree_caractere() * octets.len() as u32;
        let reponse = verrou(&self.temoin.appareil).recevoir(octets);
        self.entree.extend(reponse);
        Ok(())
    }

    fn lire(&mut self, delai: Duration) -> io::Result<Vec<u8>> {
        self.verifier()?;
        if self.entree.is_empty() {
            self.horloge.attendre(delai);
            return Ok(Vec::new());
        }
        Ok(self.entree.drain(..).collect())
    }

    fn vider_entree(&mut self) -> io::Result<()> {
        self.verifier()?;
        self.entree.clear();
        Ok(())
    }

    fn attendre_emission(&mut self) -> io::Result<()> {
        self.verifier()?;
        let maintenant = self.horloge.maintenant();
        if self.fin_emission > maintenant {
            self.horloge.attendre(self.fin_emission - maintenant);
        }
        self.noter(Evenement::EmissionFinie)
    }

    fn rts(&mut self, niveau: bool) -> io::Result<()> {
        self.noter(Evenement::Rts(niveau))
    }

    fn dtr(&mut self, niveau: bool) -> io::Result<()> {
        self.noter(Evenement::Dtr(niveau))
    }

    fn break_ligne(&mut self, actif: bool) -> io::Result<()> {
        self.noter(Evenement::Break(actif))?;
        let t = self.horloge.maintenant();
        if actif {
            self.debut_break = Some(t);
        } else if let Some(debut) = self.debut_break.take() {
            verrou(&self.temoin.appareil).break_recu(t.saturating_sub(debut));
        }
        Ok(())
    }
}

/// Appareil qui ne répond jamais (vitesse ou format faux, rien au bout du câble).
pub struct Muet;

impl Appareil for Muet {
    fn recevoir(&mut self, _octets: &[u8]) -> Vec<u8> {
        Vec::new()
    }
}
