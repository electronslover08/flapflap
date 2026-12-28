//! Sorties du fil série vers l'interface : événements Tauri.
//!
//! | Événement     | Contenu                                               |
//! |---------------|-------------------------------------------------------|
//! | `journal`     | `{ heure, message, niveau }` (heure locale HH:MM:SS ;  |
//! |               | message : `{ cle, params }`, traduit par l'interface) |
//! | `etat`        | état de la liaison (connecté, cible, port, occupé...) |
//! |               | et `veille` : fin de l'affichage, ou veille en cours  |
//! | `alertes`     | alertes du tableau, messages (liste vide : effacer)   |
//! | `relu`        | positions relues par R2, ou null                      |
//! | `envoye`      | dernier envoi : `{ genre, suivi, positions }`, genre  |
//! |               | `affichage`, `bini` ou `bleu`                         |
//! | `progression` | recherche des modules : adresse interrogée, null = fin |
//! | `gare`        | état du suivi « Comme en gare » (`gare::EtatGare`)    |
//! | `fermeture`   | la croix a été cliquée : enregistrer puis `quitter`   |

use flapflap_core::horloge::DateHeure;
use flapflap_core::message::Message;
use flapflap_core::service::{Envoi, EtatService, Sortie};
use flapflap_core::Niveau;
use serde::Serialize;
use std::sync::OnceLock;
use tauri::{AppHandle, Emitter};

#[derive(Default)]
pub struct SortieTauri {
    app: OnceLock<AppHandle>,
}

#[derive(Clone, Serialize)]
struct LigneJournal<'a> {
    heure: String,
    message: &'a Message,
    niveau: Niveau,
}

impl SortieTauri {
    /// Branche la sortie sur l'application (au démarrage, avant tout envoi).
    pub fn attacher(&self, app: AppHandle) {
        let _ = self.app.set(app);
    }

    pub fn emettre<S: Serialize + Clone>(&self, evenement: &str, contenu: S) {
        if let Some(app) = self.app.get() {
            let _ = app.emit(evenement, contenu);
        }
    }
}

impl Sortie for SortieTauri {
    fn journal(&self, message: &Message, niveau: Niveau) {
        self.emettre("journal", LigneJournal { heure: heure_locale().heure_texte(), message, niveau });
    }

    fn etat(&self, etat: &EtatService) {
        self.emettre("etat", etat.clone());
    }

    fn alertes(&self, alertes: &[Message]) {
        self.emettre("alertes", alertes.to_vec());
    }

    fn relu(&self, positions: Option<&[Option<i32>]>) {
        self.emettre("relu", positions.map(<[_]>::to_vec));
    }

    fn progression(&self, adresse: Option<u8>) {
        self.emettre("progression", adresse);
    }

    fn envoye(&self, envoi: &Envoi) {
        self.emettre("envoye", envoi.clone());
    }
}

/// Heure locale de Windows (GetLocalTime).
#[cfg(windows)]
pub fn heure_locale() -> DateHeure {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    // SAFETY : GetLocalTime remplit la structure fournie, sans autre effet.
    let t = unsafe {
        let mut t: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    DateHeure {
        annee: t.wYear,
        mois: t.wMonth as u8,
        jour: t.wDay as u8,
        heure: t.wHour as u8,
        minute: t.wMinute as u8,
        seconde: t.wSecond as u8,
    }
}

/// L'application ne vise que Windows : ailleurs, pas d'heure locale.
#[cfg(not(windows))]
pub fn heure_locale() -> DateHeure {
    DateHeure::default()
}
