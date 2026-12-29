//! Cœur de l'application FLAPFLAP (tableaux CFF à palettes ; Sierre, voie 3, est
//! le seul intégré avec ses textes et le seul essayé).
//!
//! Aucune dépendance à Tauri : protocole du contrôleur COTAP-I, protocole du
//! bus des modules, simulateurs, assistant Palinc et réglages se testent avec
//! `cargo test -p flapflap-core`, sans fenêtre ni port série réel.

pub mod apparence;
pub mod bus_modules;
pub mod calibration;
pub mod codes_relus;
pub mod cotapi;
pub mod diagnostic;
pub mod horaire;
pub mod horloge;
mod json_strict;
pub mod liaison;
pub mod message;
pub mod modules_cotapi;
pub mod palinc;
pub mod panneau;
pub mod port;
pub mod preferences;
pub mod reglages;
pub mod reparation;
pub mod service;
pub mod simulateur;
pub mod tables;

use serde::Serialize;

/// Sortie du journal détaillé (octets envoyés et reçus).
pub type Journal = std::sync::Arc<dyn Fn(message::Message) + Send + Sync>;

/// Niveau d'une ligne du journal (couleur, barre d'état).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Niveau {
    Info,
    Ok,
    Alerte,
    Erreur,
    /// Détail des octets : ni couleur ni barre d'état.
    Octets,
}

/// Écrit une ligne au journal.
pub type Consigner<'a> = &'a dyn Fn(message::Message, Niveau);
