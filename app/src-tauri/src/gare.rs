//! « Comme en gare » : suit l'horaire de la voie choisie et envoie les trains
//! au tableau par `Service::executer_suivi`.
//!
//! Commandes et état déclarés (0.8.0, phase 0) ; le suivi n'est pas encore
//! écrit : `gare_demarrer` rend `gare.erreur.indisponible`.

use flapflap_core::message::Message;
use flapflap_core::msg;
use serde::Serialize;

/// État du suivi (événement `gare`, commande `gare_etat`).
#[derive(Clone, Debug, Default, Serialize)]
pub struct EtatGare {
    pub actif: bool,
    /// Dernière information ou raison de l'arrêt.
    pub message: Option<Message>,
}

#[tauri::command]
pub async fn gare_demarrer(voie: String) -> Result<EtatGare, Message> {
    let _ = voie;
    Err(msg!("gare.erreur.indisponible"))
}

#[tauri::command]
pub async fn gare_arreter() -> Result<EtatGare, Message> {
    Ok(EtatGare::default())
}

#[tauri::command]
pub fn gare_etat() -> EtatGare {
    EtatGare::default()
}
