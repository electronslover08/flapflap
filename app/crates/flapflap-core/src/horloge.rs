//! Temps des opérations série : horloge réelle, ou virtuelle pour les tests.
//!
//! Toutes les attentes du protocole (délais de réponse, RTS, BREAK, pause
//! après les commandes, vérification) passent par ce trait. Avec l'horloge
//! virtuelle, une attente avance le temps sans dormir : la recherche des 256
//! adresses se teste en quelques millisecondes.

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Date et heure locales (journal, Palinc.log). Fournies par l'application
/// (GetLocalTime sous Windows) : la bibliothèque standard n'a pas l'heure
/// locale, et les tests peuvent ainsi fixer l'heure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DateHeure {
    pub annee: u16,
    pub mois: u8,
    pub jour: u8,
    pub heure: u8,
    pub minute: u8,
    pub seconde: u8,
}

impl DateHeure {
    /// « 09:05:07 ».
    pub fn heure_texte(&self) -> String {
        format!("{:02}:{:02}:{:02}", self.heure, self.minute, self.seconde)
    }

    /// « 26-10-26 » (jour-mois-année sur deux chiffres, comme Palinc.log).
    pub fn date_courte(&self) -> String {
        format!("{:02}-{:02}-{:02}", self.jour, self.mois, self.annee % 100)
    }
}

/// Source de l'heure locale.
pub type HeureLocale = Arc<dyn Fn() -> DateHeure + Send + Sync>;

pub trait Horloge: Send + Sync {
    /// Temps écoulé depuis une origine fixe (monotone).
    fn maintenant(&self) -> Duration;
    /// Millisecondes depuis 1970, UTC : pour montrer une heure, pas pour compter.
    fn epoque_ms(&self) -> i64;
    fn attendre(&self, duree: Duration);
}

/// `Instant` et `thread::sleep` (précision < 1 ms mesurée sous Windows 11).
pub struct HorlogeReelle {
    origine: Instant,
}

impl HorlogeReelle {
    pub fn new() -> Self {
        HorlogeReelle { origine: Instant::now() }
    }
}

impl Default for HorlogeReelle {
    fn default() -> Self {
        Self::new()
    }
}

impl Horloge for HorlogeReelle {
    fn maintenant(&self) -> Duration {
        self.origine.elapsed()
    }

    fn epoque_ms(&self) -> i64 {
        SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
    }

    fn attendre(&self, duree: Duration) {
        std::thread::sleep(duree);
    }
}

/// Le temps n'avance que par `attendre` (et `avancer`).
#[derive(Default)]
pub struct HorlogeVirtuelle {
    t: Mutex<Duration>,
    /// Écart de l'heure montrée, en millisecondes.
    ecart: AtomicI64,
}

impl HorlogeVirtuelle {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn avancer(&self, duree: Duration) {
        *self.t.lock().unwrap_or_else(|p| p.into_inner()) += duree;
    }

    /// L'heure du PC est corrigée, sans que le temps passe.
    pub fn corriger(&self, ms: i64) {
        self.ecart.fetch_add(ms, Ordering::Relaxed);
    }
}

impl Horloge for HorlogeVirtuelle {
    fn maintenant(&self) -> Duration {
        *self.t.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn epoque_ms(&self) -> i64 {
        self.maintenant().as_millis() as i64 + self.ecart.load(Ordering::Relaxed)
    }

    fn attendre(&self, duree: Duration) {
        self.avancer(duree);
    }
}
