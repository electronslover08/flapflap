//! Mises à jour : recherche, téléchargement et installation d'une version
//! publiée (module officiel `tauri-plugin-updater`).
//!
//! - Adresse unique, dans `tauri.conf.json` : `latest.json` de la dernière
//!   version publiée du dépôt. Rien n'est envoyé : ni version, ni réglages ;
//!   GitHub voit l'adresse IP, comme pour toute page lue.
//! - Le paquet n'est accepté que signé par la clé du projet, pour la version
//!   annoncée (`requireSignedVersion`) : le module le vérifie après le
//!   téléchargement, puis de nouveau avant l'installation.
//! - Rien ne part sans l'interface : elle demande l'accord avant la première
//!   recherche automatique, et l'installation vient toujours d'un clic.
//! - Installation : le port est fermé et le fil série réservé
//!   (`Service::reserver_arret`), donc jamais pendant une opération ni pendant
//!   le travail sur un module. Le processus se termine ensuite, et
//!   l'installateur relance l'application avec les mêmes arguments.

use flapflap_core::message::Message;
use flapflap_core::msg;
use serde::Serialize;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_updater::{Error, Update, UpdaterExt};

use crate::commandes::Etat;

type Res<T> = Result<T, Message>;

/// Recherche : réponse attendue au plus ce temps (sans Internet, l'échec est
/// signalé sans bloquer l'interface).
const DELAI_RECHERCHE: Duration = Duration::from_secs(20);
/// Téléchargement : temps le plus long sans rien recevoir.
const DELAI_SILENCE: Duration = Duration::from_secs(30);

/// Version trouvée, puis paquet téléchargé et vérifié.
#[derive(Default)]
pub struct EtatMaj {
    trouvee: Mutex<Option<Update>>,
    paquet: Mutex<Option<Vec<u8>>>,
}

fn verrou<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Ce que l'interface montre d'une nouvelle version.
#[derive(Clone, Debug, Serialize)]
pub struct MajDisponible {
    pub version: String,
    /// Nouveautés, en texte simple (paragraphes séparés par une ligne vide).
    pub notes: String,
}

/// Événement `maj_progression` : octets reçus, total si le serveur l'annonce.
#[derive(Clone, Serialize)]
struct Progression {
    recu: u64,
    total: Option<u64>,
}

/// Erreur du module, dans un message que l'interface traduit.
fn erreur(e: Error) -> Message {
    match e {
        Error::Reqwest(_) | Error::Network(_) => msg!("maj.erreur.reseau", erreur = e.to_string()),
        Error::ReleaseNotFound | Error::Serialization(_) | Error::TargetNotFound(_) | Error::TargetsNotFound(_) => msg!("maj.erreur.annonce", erreur = e.to_string()),
        Error::Minisign(_) | Error::Base64(_) | Error::SignatureUtf8(_) | Error::SignedVersionMismatch { .. } | Error::MissingSignedVersion => {
            msg!("maj.erreur.signature", erreur = e.to_string())
        }
        autre => msg!("maj.erreur.autre", erreur = autre.to_string()),
    }
}

/// Cherche une version plus récente que celle-ci. Refusé avec le matériel
/// simulé : les essais et les captures ne vont jamais sur Internet.
#[tauri::command]
pub async fn maj_chercher(app: AppHandle, etat: State<'_, Etat>, maj: State<'_, EtatMaj>) -> Res<Option<MajDisponible>> {
    if etat.demarrage.simulateur {
        return Err(msg!("maj.erreur.simulateur"));
    }
    let chercheur = app
        .updater_builder()
        .timeout(DELAI_RECHERCHE)
        .configure_client(|c| c.connect_timeout(DELAI_RECHERCHE).read_timeout(DELAI_SILENCE))
        .build()
        .map_err(erreur)?;
    let trouvee = chercheur.check().await.map_err(erreur)?.map(|mut u| {
        // le délai de la recherche ne vaut pas pour le téléchargement entier
        u.timeout = None;
        u
    });
    let annonce = trouvee.as_ref().map(|u| MajDisponible { version: u.version.clone(), notes: u.body.clone().unwrap_or_default().replace("\r\n", "\n") });
    *verrou(&maj.paquet) = None;
    *verrou(&maj.trouvee) = trouvee;
    Ok(annonce)
}

/// Télécharge la version trouvée et vérifie sa signature ; l'application
/// reste utilisable pendant ce temps.
#[tauri::command]
pub async fn maj_telecharger(app: AppHandle, maj: State<'_, EtatMaj>) -> Res<()> {
    let Some(update) = verrou(&maj.trouvee).clone() else { return Err(msg!("maj.erreur.rien")) };
    if verrou(&maj.paquet).is_some() {
        return Ok(()); // déjà là : l'installation avait été refusée
    }
    let mut recu = 0u64;
    let octets = update
        .download(
            |n, total| {
                recu += n as u64;
                let _ = app.emit("maj_progression", Progression { recu, total });
            },
            || {},
        )
        .await
        .map_err(erreur)?;
    *verrou(&maj.paquet) = Some(octets);
    Ok(())
}

/// Installe le paquet téléchargé. L'interface a déjà enregistré réglages et
/// préférences. Ne revient qu'en cas de refus ou d'échec : sinon, le processus
/// se termine et l'installateur prend la suite.
#[tauri::command]
pub async fn maj_installer(etat: State<'_, Etat>, maj: State<'_, EtatMaj>) -> Res<()> {
    let (Some(update), Some(paquet)) = (verrou(&maj.trouvee).clone(), verrou(&maj.paquet).clone()) else { return Err(msg!("maj.erreur.rien")) };
    let service = Arc::clone(&etat.service);
    tauri::async_runtime::spawn_blocking(move || {
        service.reserver_arret()?;
        update.install(paquet).map_err(|e| {
            service.liberer_arret();
            erreur(e)
        })
    })
    .await
    .map_err(|e| msg!("brut", texte = e.to_string()))?
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chaque famille d'erreurs a son message : un paquet mal signé ne doit
    /// jamais passer pour une panne de réseau.
    #[test]
    fn familles_d_erreurs() {
        assert_eq!(erreur(Error::Network("404".into())).cle, "maj.erreur.reseau");
        assert_eq!(erreur(Error::ReleaseNotFound).cle, "maj.erreur.annonce");
        assert_eq!(erreur(Error::MissingSignedVersion).cle, "maj.erreur.signature");
        assert_eq!(erreur(Error::SignedVersionMismatch { signed: "0.7.0".into(), announced: "0.8.0".into() }).cle, "maj.erreur.signature");
        assert_eq!(erreur(Error::UnsupportedArch).cle, "maj.erreur.autre");
    }

    /// Version prête à publier (outils/publier.py) : l'installateur est bien
    /// signé par la clé que vérifient les FlapFlap installés, pour la version
    /// et l'adresse annoncées dans latest.json.
    #[test]
    #[ignore = "demande FLAPFLAP_PUBLICATION (outils/publier.py)"]
    fn paquet_publie() {
        use base64::Engine;
        let decoder = |x: &str| String::from_utf8(base64::engine::general_purpose::STANDARD.decode(x).unwrap()).unwrap();
        let dossier = std::path::PathBuf::from(std::env::var("FLAPFLAP_PUBLICATION").expect("FLAPFLAP_PUBLICATION"));
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let annonce: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dossier.join("latest.json")).unwrap()).unwrap();
        let v = env!("CARGO_PKG_VERSION");
        assert_eq!(annonce["version"], v);
        let w = &annonce["platforms"]["windows-x86_64"];
        let nom = format!("FLAPFLAP_{v}_x64-setup.exe");
        assert_eq!(w["url"], format!("https://github.com/electronslover08/flapflap/releases/download/v{v}/{nom}"));
        let cle = minisign_verify::PublicKey::decode(&decoder(conf["plugins"]["updater"]["pubkey"].as_str().unwrap())).unwrap();
        let signature = minisign_verify::Signature::decode(&decoder(w["signature"].as_str().unwrap())).unwrap();
        cle.verify(&std::fs::read(dossier.join(&nom)).unwrap(), &signature, true).expect("installateur mal signé");
        assert!(signature.trusted_comment().contains(v), "version signée : {}", signature.trusted_comment());
        println!("{nom} : signature valide, {}", signature.trusted_comment());
    }

    /// Configuration livrée : une seule adresse, en HTTPS, sur le dépôt du
    /// projet ; version signée exigée ; aucune option « dangereuse ».
    #[test]
    fn configuration() {
        let c: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let u = &c["plugins"]["updater"];
        assert_eq!(u["endpoints"], serde_json::json!(["https://github.com/electronslover08/flapflap/releases/latest/download/latest.json"]));
        assert_eq!(u["requireSignedVersion"], true);
        assert!(u["pubkey"].as_str().is_some_and(|k| k.len() > 100));
        assert!(u.as_object().unwrap().keys().all(|k| !k.starts_with("dangerous")));
    }
}
