//! Tables du tableau de Sierre, lues dans `app/tables/flapflap.json`.
//!
//! Ce fichier est produit par `outils/exporter_tables.py` depuis fia_flapflap.py,
//! fia_modules.py et fia_gui.py : une seule source, aucune table recopiée à la
//! main. Il est intégré à l'exécutable et lu une fois, au premier accès. Les
//! constantes scalaires du protocole restent des `const` Rust ; un test vérifie
//! qu'elles égalent le JSON.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

const JSON: &str = include_str!("../../../tables/flapflap.json");

/// Position spéciale « module absent » (code `@`), comme `F.POSITION_ABSENTE`.
pub const POSITION_ABSENTE: i32 = -1;

/// Un module du tableau (ordre des codes dans le message).
#[derive(Debug)]
pub struct Champ {
    pub cle: String,
    pub libelle: String,
    /// 40 ou 62.
    pub positions: usize,
    textes: Vec<Option<String>>,
    /// Palettes encore présentes mais plus valables. Information seulement :
    /// aucune fonction du cœur ne les exclut, sauf la validation de `bini`.
    pub obsoletes: BTreeSet<usize>,
}

impl Champ {
    /// Nom du module, traduisible (`module.<clé>` de fr.json, égal au libellé
    /// de la table en français : test `noms_des_modules_egaux_aux_libelles`).
    pub fn nom(&self) -> crate::message::Message {
        use crate::msg;
        match self.cle.as_str() {
            "heure" => msg!("module.heure"),
            "minute" => msg!("module.minute"),
            "retard" => msg!("module.retard"),
            "categorie" => msg!("module.categorie"),
            "via1" => msg!("module.via1"),
            "remarque" => msg!("module.remarque"),
            "via2" => msg!("module.via2"),
            "destination" => msg!("module.destination"),
            _ => msg!("brut", texte = &self.libelle),
        }
    }

    /// Texte sérigraphié d'une position (None : palette vide ou hors plage).
    pub fn texte(&self, position: usize) -> Option<&str> {
        self.textes.get(position).and_then(|t| t.as_deref())
    }

    /// Positions qui portent un texte, dans l'ordre croissant.
    pub fn positions_avec_texte(&self) -> impl Iterator<Item = (usize, &str)> {
        self.textes.iter().enumerate().filter_map(|(p, t)| t.as_deref().map(|t| (p, t)))
    }

    /// Position neutre (sans texte) : la dernière palette.
    pub fn neutre(&self) -> i32 {
        self.positions as i32 - 1
    }

    /// Table des codes du module (40 ou 62 caractères).
    pub fn codes(&self) -> &'static str {
        tables().codes(self.positions)
    }
}

#[derive(Debug, Deserialize)]
struct ChampBrut {
    cle: String,
    libelle: String,
    positions: usize,
    textes: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize)]
pub struct Controle {
    #[serde(rename = "SOH")]
    pub soh: u8,
    #[serde(rename = "STX")]
    pub stx: u8,
    #[serde(rename = "EOT")]
    pub eot: u8,
    #[serde(rename = "NL")]
    pub nl: u8,
    #[serde(rename = "HOME")]
    pub home: u8,
    #[serde(rename = "ERP")]
    pub erp: u8,
    #[serde(rename = "DC2")]
    pub dc2: u8,
    #[serde(rename = "DC3")]
    pub dc3: u8,
    pub code_min: u8,
    pub code_max: u8,
}

#[derive(Debug, Deserialize)]
pub struct Bus {
    pub debut: u8,
    pub aller: u8,
    pub zero: u8,
    pub pas: u8,
    pub impulsion: u8,
    pub calib_valider: u8,
    pub calib_debut: u8,
    pub changer_adresse: u8,
    pub lire_position: u8,
    pub lire_etat: u8,
    pub lire_version: u8,
    pub lire_type: u8,
    pub lire_serie: u8,
    pub adresse_neuve: u8,
    pub longueur_reponse: BTreeMap<String, usize>,
    /// Type lu (DD) -> nombre de palettes.
    pub types: BTreeMap<String, u32>,
}

#[derive(Debug, Deserialize)]
pub struct CourantRotation {
    pub petit: String,
    pub grand: String,
}

#[derive(Debug, Deserialize)]
pub struct Palinc {
    pub nb_positions: Vec<String>,
    pub type_par_positions: BTreeMap<String, u8>,
    pub limites_pulses: BTreeMap<String, [u32; 2]>,
    pub courant_repos: String,
    pub courant_rotation: CourantRotation,
    pub champs_protocole: Vec<[String; 2]>,
    pub remarques_protocole: Vec<String>,
    pub entete_protocole: String,
    pub grands_sierre: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct Constantes {
    pub adresse_defaut: u8,
    pub intervalle_renvoi_s: u64,
    pub intervalle_maintien_s: u64,
    pub delai_apres_break_s: f64,
    pub essais_question: u32,
    pub pause_commandes_s: f64,
    pub fifo_emission: u32,
    pub delai_verif_s: u32,
    pub delai_verif_min_s: u32,
    pub delai_verif_max_s: u32,
    pub delai_sauvegarde_ms: u64,
    pub version_reglages: u32,
}

#[derive(Debug, Deserialize)]
pub struct Cibles {
    pub tableau: String,
    pub modules: String,
}

#[derive(Debug, Deserialize)]
pub struct Liaisons {
    pub envoi_seul: String,
    pub relecture: String,
}

#[derive(Debug, Deserialize)]
pub struct Textes {
    pub cibles: Cibles,
    pub liaisons: Liaisons,
    /// Libellé -> valeur enregistrée (« Système » -> « system »).
    pub themes: BTreeMap<String, String>,
}

/// Dessin d'une palette (`palettes` du JSON : une par position).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Palette {
    pub texte: String,
    pub fond: String,
    pub couleur_texte: String,
    pub italique: bool,
    pub oeil: bool,
    pub zone_gauche: Option<String>,
    pub cartouche: Option<String>,
    /// Couleurs de la zone gauche (None : texte noir sur blanc).
    #[serde(default)]
    pub zone_gauche_fond: Option<String>,
    #[serde(default)]
    pub zone_gauche_texte: Option<String>,
}

impl Palette {
    /// Tout ce qui est imprimé, de gauche à droite : zone gauche, texte,
    /// cartouche (« S7 » peut n'exister que dans la zone gauche).
    pub fn texte_complet(&self) -> String {
        let parties = [self.zone_gauche.as_deref(), Some(self.texte.as_str()), self.cartouche.as_deref()];
        let parties: Vec<&str> = parties.into_iter().flatten().filter(|t| !t.is_empty()).collect();
        parties.join(" ")
    }
}

/// Façade de Sierre, en millimètres.
#[derive(Debug, Deserialize)]
pub struct Disposition {
    /// Clé du module -> (ligne, x, largeur).
    pub modules: BTreeMap<String, (u8, u32, u32)>,
    /// Bande fixe de la ligne 1 : (x, largeur).
    pub cache_ligne1: (u32, u32),
    pub haut_module_mm: u32,
    pub ecart_mm: u32,
    /// Mot écrit sur la plaque de voie.
    pub mot_voie: String,
}

#[derive(Debug, Deserialize)]
struct Brut {
    controle: Controle,
    codes: BTreeMap<String, String>,
    codes_40_relus: BTreeMap<String, usize>,
    non_relu: String,
    neutre: String,
    absent: String,
    position_absente: i32,
    oeil: String,
    champs: Vec<ChampBrut>,
    obsoletes: BTreeMap<String, BTreeSet<usize>>,
    palettes: BTreeMap<String, Vec<Palette>>,
    disposition: Disposition,
    r4_signif: BTreeMap<String, String>,
    config_r4_attendue: String,
    bus: Bus,
    palinc: Palinc,
    constantes: Constantes,
    textes: Textes,
}

/// Contenu du JSON utile au protocole et au tableau de Sierre
/// (`panneau.rs`) ; l'interface lit le même fichier.
#[derive(Debug)]
pub struct Tables {
    pub controle: Controle,
    codes_40: String,
    codes_62: String,
    /// Codes rendus par R2/R3 autrement qu'envoyés (modules de 40).
    pub codes_40_relus: BTreeMap<char, usize>,
    /// Module non trouvé, dans R2.
    pub non_relu: char,
    pub neutre: char,
    pub absent: char,
    pub position_absente: i32,
    pub oeil: String,
    pub champs: Vec<Champ>,
    /// Dessin de chaque position, par module.
    pub palettes: BTreeMap<String, Vec<Palette>>,
    pub disposition: Disposition,
    pub r4_signif: BTreeMap<char, String>,
    pub config_r4_attendue: String,
    pub bus: Bus,
    pub palinc: Palinc,
    pub constantes: Constantes,
    pub textes: Textes,
}

impl Tables {
    /// Codes ASCII d'un module de 40 ou 62 positions.
    pub fn codes(&self, positions: usize) -> &str {
        if positions == 40 {
            &self.codes_40
        } else {
            &self.codes_62
        }
    }

    pub fn champ(&self, cle: &str) -> Option<&Champ> {
        self.champs.iter().find(|c| c.cle == cle)
    }
}

fn un_caractere(s: &str, nom: &str) -> char {
    let mut c = s.chars();
    match (c.next(), c.next()) {
        (Some(x), None) => x,
        _ => panic!("tables : « {nom} » doit être un seul caractère"),
    }
}

fn convertir(mut b: Brut) -> Tables {
    let champs = b
        .champs
        .into_iter()
        .map(|c| {
            let mut textes = vec![None; c.positions];
            for (p, t) in c.textes {
                let p: usize = p.parse().expect("tables : position non numérique");
                textes[p] = Some(t);
            }
            let obsoletes = b.obsoletes.remove(&c.cle).expect("tables : module sans liste « obsoletes »");
            Champ { cle: c.cle, libelle: c.libelle, positions: c.positions, textes, obsoletes }
        })
        .collect();
    Tables {
        controle: b.controle,
        codes_40: b.codes["40"].clone(),
        codes_62: b.codes["62"].clone(),
        codes_40_relus: b.codes_40_relus.into_iter().map(|(k, v)| (un_caractere(&k, "codes_40_relus"), v)).collect(),
        non_relu: un_caractere(&b.non_relu, "non_relu"),
        neutre: un_caractere(&b.neutre, "neutre"),
        absent: un_caractere(&b.absent, "absent"),
        position_absente: b.position_absente,
        oeil: b.oeil,
        champs,
        palettes: b.palettes,
        disposition: b.disposition,
        r4_signif: b.r4_signif.into_iter().map(|(k, v)| (un_caractere(&k, "r4_signif"), v)).collect(),
        config_r4_attendue: b.config_r4_attendue,
        bus: b.bus,
        palinc: b.palinc,
        constantes: b.constantes,
        textes: b.textes,
    }
}

/// Tables lues une fois. Le JSON est intégré à la compilation et contrôlé par
/// les tests : une erreur de lecture ne peut venir que d'un fichier modifié à
/// la main, d'où la panique.
pub fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        convertir(serde_json::from_str(JSON).expect("app/tables/flapflap.json illisible"))
    })
}

/// Les 8 modules, dans l'ordre du message.
pub fn champs() -> &'static [Champ] {
    &tables().champs
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn json_lisible_et_coherent() {
        let t = tables();
        assert_eq!(t.codes(40).chars().count(), 40);
        assert_eq!(t.codes(62).chars().count(), 62);
        for n in [40, 62] {
            let uniques: HashSet<char> = t.codes(n).chars().collect();
            assert_eq!(uniques.len(), n, "codes en double ({n} positions)");
            assert!(t.codes(n).ends_with(t.neutre), "neutre = dernière palette");
            assert!(!t.codes(n).contains(t.absent));
        }
        let cles: Vec<&str> = champs().iter().map(|c| c.cle.as_str()).collect();
        assert_eq!(
            cles,
            ["heure", "minute", "retard", "categorie", "via1", "remarque", "via2", "destination"]
        );
        for c in champs() {
            assert!(c.positions == 40 || c.positions == 62);
            assert!(c.texte(c.positions - 1).is_none(), "{} : le neutre n'a pas de texte", c.cle);
            assert!(c.obsoletes.iter().all(|&p| c.texte(p).is_some()), "{} : obsolète sans texte", c.cle);
            assert_eq!(t.palettes[&c.cle].len(), c.positions);
            assert!(t.disposition.modules.contains_key(&c.cle));
        }
        assert_eq!(t.config_r4_attendue, "46466666");
        assert_eq!(t.position_absente, POSITION_ABSENTE);
    }

    #[test]
    fn exemples_connus() {
        let t = tables();
        let dest = t.champ("destination").unwrap();
        assert_eq!(dest.texte(26), Some("Lausanne"));
        let minute = t.champ("minute").unwrap();
        assert_eq!(minute.texte(0), Some("31"));
        assert_eq!(minute.texte(30), Some("00"));
        assert_eq!(minute.texte(29), None);
        assert_eq!(t.champ("heure").unwrap().texte(14), Some("14."));
    }
}
