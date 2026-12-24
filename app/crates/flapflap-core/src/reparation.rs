//! « Réparer le module » : remet le type (nombre de palettes, largeur) et
//! l'adresse prévus sur le tableau de Sierre, à travers le contrôleur.
//!
//! Ici, les décisions, sans port ni fichier : ce qu'il faut écrire, et tous les
//! refus. L'ordre des opérations est dans service/programmation.rs (`reparer`) :
//! recherche complète, relecture du module, sauvegarde sur le disque, trames
//! montrées, confirmation, écriture, relecture.
//!
//! Trames reconstruites d'après Palinc_Test ; type et adresse écrits et relus
//! justes sur le vrai tableau le 24.12.2026.

use std::path::PathBuf;

use crate::calibration::{LIGNE_SERIE, LIGNE_TABLE, LIGNE_TYPE};
use crate::cotapi::hexa;
use crate::message::{liste, Message, Param, VIRGULE};
use crate::modules_cotapi::{decrire_type, Ecriture, Fiche, TYPE_LARGE};
use crate::msg;
use crate::palinc::Confirmation;
use crate::tables::{champs, tables, Champ};

/// Type attendu d'un module de Sierre : 01 ou 02, plus 40 au-delà de 180 mm.
pub fn type_sierre(c: &Champ) -> Option<u8> {
    let palinc = &tables().palinc;
    let simple = *palinc.type_par_positions.get(&c.positions.to_string())?;
    Some(if palinc.grands_sierre.contains(&c.cle) { simple | TYPE_LARGE } else { simple })
}

fn nom(cle: &str) -> Message {
    match cle {
        "heure" => msg!("module.heure"),
        "minute" => msg!("module.minute"),
        "retard" => msg!("module.retard"),
        "categorie" => msg!("module.categorie"),
        "via1" => msg!("module.via1"),
        "remarque" => msg!("module.remarque"),
        "via2" => msg!("module.via2"),
        _ => msg!("module.destination"),
    }
}

/// Ce qui sera écrit, décidé avant toute écriture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// Le module tel qu'il a été lu.
    pub avant: Fiche,
    pub place: String,
    pub adresse: u8,
    pub type_module: u8,
    /// Modules de même taille qui répondent bien ce type sur ce tableau.
    pub temoins: Vec<String>,
}

impl Plan {
    /// `fiches` : tous les modules de la dernière recherche complète ;
    /// `avant` : le module à réparer, relu à l'instant.
    pub fn preparer(fiches: &[Fiche], avant: Fiche, place: &str) -> Result<Plan, Message> {
        let trois = |a: u8| format!("{a:03}");
        let Some((rang, c)) = champs().iter().enumerate().find(|(_, c)| c.cle == place) else {
            return Err(msg!("reparer.choisir_place"));
        };
        let (adresse, Some(type_module)) = (rang as u8, type_sierre(c)) else {
            return Err(msg!("reparer.choisir_place"));
        };
        let (Some(type_lu), Some(lue), Some(_)) = (avant.type_module, avant.adresse_lue, &avant.serie) else {
            return Err(msg!("reparer.illisible", adresse = trois(avant.adresse)));
        };
        if lue != avant.adresse {
            return Err(msg!("reparer.adresse_incoherente", adresse = trois(avant.adresse), lue = trois(lue)));
        }
        if type_lu == type_module && lue == adresse {
            return Err(msg!("reparer.rien_a_faire", adresse = trois(adresse), code = decrire_type(Some(type_lu))));
        }
        let autres = || fiches.iter().filter(|f| f.adresse != avant.adresse);
        if autres().any(|f| f.adresse == adresse) {
            return Err(msg!("reparer.place_occupee", adresse = trois(adresse)));
        }
        // Certaines commandes agissent aussi sur les adresses supérieures.
        if let Some(f) = autres().find(|f| f.adresse > avant.adresse) {
            return Err(msg!("reparer.adresse_plus_haute", autre = trois(f.adresse), adresse = trois(avant.adresse)));
        }
        // Les modules de même taille doivent répondre le type que l'on va écrire.
        let semblables: Vec<(&Champ, u8)> = champs()
            .iter()
            .enumerate()
            .filter(|(i, c)| *i != rang && type_sierre(c) == Some(type_module))
            .filter_map(|(i, c)| Some((c, autres().find(|f| usize::from(f.adresse) == i)?.type_module?)))
            .collect();
        let temoins: Vec<String> =
            semblables.iter().filter(|(_, t)| *t == type_module).map(|(c, _)| c.cle.clone()).collect();
        if let (true, Some((c, t))) = (temoins.is_empty(), semblables.first()) {
            return Err(msg!(
                "reparer.table_douteuse",
                module = nom(&c.cle),
                lu = decrire_type(Some(*t)),
                attendu = decrire_type(Some(type_module)),
            ));
        }
        Ok(Plan { avant, place: place.to_owned(), adresse, type_module, temoins })
    }

    /// Écritures nécessaires, dans l'ordre : le type, puis l'adresse.
    pub fn ecritures(&self) -> Vec<Ecriture> {
        let a = self.avant.adresse;
        let mut e = Vec::new();
        if self.avant.type_module != Some(self.type_module) {
            e.push(Ecriture::Type { adresse: a, valeur: self.type_module });
        }
        if a != self.adresse {
            e.push(Ecriture::Adresse { adresse: a, nouvelle: self.adresse });
        }
        e
    }

    pub fn nom(&self) -> Message {
        nom(&self.place)
    }

    /// Texte à confirmer : valeurs lues, trames exactes, sauvegarde.
    pub fn confirmation(&self, cotapi: u8, sauvegarde: &Sauvegarde) -> Confirmation {
        let ecritures = lignes_ecritures(&self.ecritures(), cotapi);
        let temoins: Message = if self.temoins.is_empty() {
            msg!("reparer.sans_temoin", code = decrire_type(Some(self.type_module)))
        } else {
            msg!("reparer.temoins", modules = liste(self.temoins.iter().map(|t| Param::from(nom(t))), VIRGULE))
        };
        Confirmation {
            titre: msg!("reparer.confirmer.titre"),
            message: msg!(
                "reparer.confirmer.message",
                module = self.nom(),
                adresse = format!("{:03}", self.avant.adresse),
                code = decrire_type(self.avant.type_module),
                serie = self.avant.serie_decimale(),
                ecritures = ecritures,
                temoins = temoins,
                chemin = sauvegarde.chemin.display().to_string(),
                lues = sauvegarde.lues.to_string(),
                total = sauvegarde.total.to_string(),
            ),
        }
    }
}

/// Trames exactes à confirmer, une par paragraphe. Les éléments d'une table de
/// calibration tiennent en une ligne : la sauvegarde les donne tous.
pub fn lignes_ecritures(ecritures: &[Ecriture], cotapi: u8) -> Param {
    let elements: Vec<String> =
        ecritures.iter().filter(|e| matches!(e, Ecriture::Element { .. })).map(|e| hexa(&e.trame())).collect();
    let mut lignes: Vec<Message> = Vec::new();
    for e in ecritures {
        let (trame, message) = (hexa(&e.trame()), hexa(&e.message(cotapi)));
        lignes.push(match *e {
            Ecriture::Type { valeur, .. } => {
                msg!("reparer.ecrire_type", code = decrire_type(Some(valeur)), trame = trame, message = message)
            }
            Ecriture::Adresse { nouvelle, .. } => {
                msg!("reparer.ecrire_adresse", adresse = format!("{nouvelle:03}"), trame = trame, message = message)
            }
            Ecriture::Serie { valeur, .. } => {
                let serie = u32::from_be_bytes(valeur).to_string();
                msg!("programmer.ecrire_serie", serie = serie, trame = trame, message = message)
            }
            Ecriture::Palette { numero, .. } => {
                msg!("programmer.ecrire_palette", numero = numero.to_string(), trame = trame, message = message)
            }
            Ecriture::OuvrirTable { .. } => msg!("programmer.ouvrir_table", trame = trame, message = message),
            Ecriture::Element { .. } => continue,
        });
    }
    if let (Some(premiere), Some(derniere)) = (elements.first(), elements.last()) {
        let nombre = elements.len().to_string();
        lignes.push(msg!("programmer.ecrire_table", nombre = nombre, premiere = premiere, derniere = derniere));
    }
    lignes
        .into_iter()
        .reduce(|premiere, seconde| msg!("reparer.deux", premiere = premiere, seconde = seconde))
        .map_or("".into(), Param::from)
}

/// Fichier écrit avant la confirmation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sauvegarde {
    pub chemin: PathBuf,
    /// Valeurs de calibration lues, sur `total`.
    pub lues: usize,
    pub total: usize,
}

/// Valeurs lues dans un module juste avant la sauvegarde.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Releve {
    pub impulsions: Option<u16>,
    pub win: Option<u8>,
    pub table: Vec<Option<u16>>,
}

/// Contenu du fichier de sauvegarde (en français, comme modules-lus.txt).
/// `calibration::lire_sauvegarde` relit le type, la série et la table.
pub fn texte_sauvegarde(
    quand: &str,
    avant: &Fiche,
    cotapi: u8,
    fiches: &[Fiche],
    releve: &Releve,
    ecritures: &[Ecriture],
) -> String {
    let nombre = |v: Option<u16>| v.map_or("?".to_owned(), |v| v.to_string());
    let table = &releve.table;
    let mut l = vec![
        format!("Sauvegarde du module {:03}, {quand}", avant.adresse),
        format!("FlapFlap {}, contrôleur {cotapi:03}", env!("CARGO_PKG_VERSION")),
        String::new(),
        avant.message().to_string(),
        format!("{LIGNE_TYPE}{}", avant.type_module.map_or("?".into(), |t| format!("{t:02X}"))),
        format!("{LIGNE_SERIE}{}", avant.serie.as_deref().map_or("?".into(), hexa)),
        format!("Position en impulsions : {} ; WIN : {}", nombre(releve.impulsions), nombre(releve.win.map(u16::from))),
        format!("{LIGNE_TABLE} (élément = valeur, ? = pas de réponse) :"),
    ];
    for (i, morceau) in table.chunks(8).enumerate() {
        let ligne = morceau.iter().enumerate().map(|(j, v)| format!("{:02} = {:>5}", i * 8 + j, nombre(*v)));
        l.push(ligne.collect::<Vec<_>>().join("   "));
    }
    l.push(String::new());
    if !ecritures.is_empty() {
        l.push("Écritures prévues (trame du module ; message complet) :".into());
        l.extend(ecritures.iter().map(|e| format!("{} ; {}", hexa(&e.trame()), hexa(&e.message(cotapi)))));
        l.push(String::new());
    }
    l.push("Tous les modules de la dernière recherche :".into());
    l.extend(fiches.iter().map(|f| f.message().to_string()));
    l.push(String::new());
    l.join("\r\n")
}

/// Les réglages durables sont-ils les mêmes (type, adresse, n° de série) ?
pub fn memes_reglages(a: &Fiche, b: &Fiche) -> bool {
    (a.type_module, a.adresse_lue, &a.serie) == (b.type_module, b.adresse_lue, &b.serie)
}
