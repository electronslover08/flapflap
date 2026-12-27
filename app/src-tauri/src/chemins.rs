//! Fichiers de l'application, hors du dépôt et hors du dossier du programme :
//!
//! ```text
//! %APPDATA%\FlapFlap\
//! ├── reglages.json             partagé avec l'interface Python (même schéma)
//! ├── preferences.json          préférences propres à l'application (apparence,
//! │                             langue…), aussi en mode --simulateur (C10)
//! ├── panneaux\<id>.json        tableaux importés (textes des palettes)
//! ├── Palinc.log                protocole des modules (format de Palinc_Test)
//! ├── reglages-simulateur.json  et Palinc-simulateur.log : mode --simulateur,
//! ├── Palinc-simulateur.log     pour ne jamais mélanger matériel simulé et réel
//! └── crash.txt                 panique éventuelle (version, fil, pile)
//! ```
//!
//! Avec `--reglages <fichier>` (captures d'écran), tous ces fichiers vont dans
//! le dossier de `<fichier>` : une capture ne touche rien d'autre.

use flapflap_core::preferences;
use flapflap_core::reglages::chemin_reglages;
use std::path::PathBuf;

pub struct Chemins {
    pub dossier: PathBuf,
    pub reglages: PathBuf,
    pub preferences: PathBuf,
    pub protocole: PathBuf,
    pub panneaux: PathBuf,
    pub crash: PathBuf,
}

impl Chemins {
    /// `reglages` : fichier imposé par `--reglages` (captures d'écran).
    pub fn new(simulateur: bool, reglages: Option<PathBuf>) -> Chemins {
        let defaut = chemin_reglages(cfg!(windows), |nom| std::env::var(nom).ok());
        let dossier = reglages.as_deref().unwrap_or(&defaut).parent().map(PathBuf::from).unwrap_or_default();
        let (fichier, protocole) = if simulateur {
            ("reglages-simulateur.json", "Palinc-simulateur.log")
        } else {
            ("reglages.json", "Palinc.log")
        };
        let prefs = if simulateur { preferences::FICHIER_SIMULATEUR } else { preferences::FICHIER };
        Chemins {
            reglages: reglages.unwrap_or_else(|| dossier.join(fichier)),
            preferences: dossier.join(prefs),
            protocole: dossier.join(protocole),
            panneaux: dossier.join("panneaux"),
            crash: dossier.join("crash.txt"),
            dossier,
        }
    }
}
