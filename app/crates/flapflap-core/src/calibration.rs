//! Table de calibration d'un module (une valeur par palette, 960 impulsions
//! par tour) : calcul de la fenêtre experte de Palinc_Test, et relecture d'un
//! fichier de sauvegarde. Sans port série : l'ordre des opérations est dans
//! service/programmation.rs.
//!
//! PRUDENCE : on ne sait pas si réécrire cette table suffit à remettre un vrai
//! module en état ; Palinc_Test l'écrit, sa notice n'en parle pas.

use crate::modules_cotapi::TYPE_LARGE;
use crate::palinc::positions_par_type;

/// Impulsions par tour (Palinc_Test 0x436f30 : 40 × 24, 80 × 12, 960 / 62).
pub const TOUR: i32 = 960;

/// Nombre de palettes d'un type lu (« 42 » : 62) ; None pour les lampes et les
/// types inconnus.
pub fn palettes(type_module: u8) -> Option<u8> {
    positions_par_type(type_module & !TYPE_LARGE)?.parse().ok().filter(|n| *n >= 40)
}

/// Lignes 5, 4 et 3 de palinc_test.cfg : 10, 09 et 08.
fn facteur(palettes: u8) -> i32 {
    match palettes {
        40 => 10,
        62 => 9,
        _ => 8,
    }
}

/// Table calculée comme Palinc_Test, `impulsions` étant la position lue par R10
/// et `visible` le numéro de la palette visible :
///   valeur(i) = impulsions − i × 960 / palettes + facteur, ramenée sur un tour,
/// rangée à partir de l'élément `visible` − 1, avec retour au début.
pub fn table_calculee(palettes: u8, impulsions: u16, visible: u8) -> Option<Vec<u16>> {
    let n = usize::from(palettes);
    if n == 0 || visible >= palettes || i32::from(impulsions) > TOUR {
        return None;
    }
    let mut table = vec![0; n];
    for i in 0..n {
        let exacte = f64::from(impulsions) - i as f64 * f64::from(TOUR) / n as f64 + f64::from(facteur(palettes));
        // Visual Basic arrondit une demie au pair
        let mut v = exacte.round_ties_even() as i32;
        if v <= 0 {
            v += TOUR;
        } else if v > TOUR {
            v -= TOUR;
        }
        table[(usize::from(visible) + n - 1 + i) % n] = u16::try_from(v).ok()?;
    }
    Some(table)
}

/// Ce qu'une sauvegarde permet de réécrire.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Relue {
    pub type_module: u8,
    pub serie: Vec<u8>,
    /// Table entière : une sauvegarde à trous n'est jamais réécrite.
    pub table: Vec<u16>,
}

/// Début des lignes relues ici, écrites par `reparation::texte_sauvegarde`.
pub const LIGNE_TYPE: &str = "Type = ";
pub const LIGNE_SERIE: &str = "Série = ";
pub const LIGNE_TABLE: &str = "Table de calibration";

/// Relit une sauvegarde ; None si une valeur manque ou ne se lit pas.
pub fn lire_sauvegarde(texte: &str) -> Option<Relue> {
    let hexa = |t: &str| t.split_whitespace().map(|o| u8::from_str_radix(o, 16).ok()).collect::<Option<Vec<u8>>>();
    let apres = |debut: &str| texte.lines().find_map(|l| l.strip_prefix(debut)).and_then(hexa);
    let &[type_module] = apres(LIGNE_TYPE)?.as_slice() else { return None };
    let serie = apres(LIGNE_SERIE).filter(|s| s.len() == 4)?;
    let mut table = Vec::new();
    for ligne in texte.lines().skip_while(|l| !l.starts_with(LIGNE_TABLE)).skip(1).take_while(|l| !l.is_empty()) {
        for morceau in ligne.split_whitespace().collect::<Vec<_>>().chunks(3) {
            let &[n, "=", valeur] = morceau else { return None };
            if n.parse() != Ok(table.len()) {
                return None;
            }
            table.push(valeur.parse().ok()?);
        }
    }
    (Some(table.len()) == palettes(type_module).map(usize::from)).then_some(Relue { type_module, serie, table })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palettes_par_type() {
        assert_eq!([0x01, 0x41, 0x02, 0x42, 0x03].map(palettes), [Some(40), Some(40), Some(62), Some(62), Some(80)]);
        assert_eq!([0x00, 0x80, 0xFF].map(palettes), [None, None, None]);
    }

    /// Valeurs posées à la main d'après la formule (P = 100, palette 1 visible).
    #[test]
    fn table_de_palinc() {
        let t = table_calculee(40, 100, 1).unwrap();
        assert_eq!(&t[..6], [110, 86, 62, 38, 14, 950]); // 110 − 120 + 960
        assert_eq!(t[39], 134); // 110 − 936 + 960
        let t = table_calculee(62, 100, 1).unwrap();
        assert_eq!(&t[..4], [109, 94, 78, 63]); // 109 − 15,48 ; − 30,97 ; − 46,45
        // palette 0 visible : le premier élément rempli est le dernier
        assert_eq!(table_calculee(40, 100, 0).unwrap()[39], 110);
        assert_eq!(table_calculee(40, 959, 1).unwrap()[0], 9);
        assert_eq!(table_calculee(40, 100, 40), None);
        for n in [40, 62, 80] {
            let mut t = table_calculee(n, 480, 7).unwrap();
            assert!(t.iter().all(|v| (1..=960).contains(v)));
            t.sort_unstable();
            t.dedup();
            assert_eq!(t.len(), usize::from(n), "aucun doublon");
        }
    }

    #[test]
    fn sauvegarde_incomplete_refusee() {
        let corps: Vec<String> = (0..40).map(|i| format!("{i:02} = {:>5}", i * 24)).collect();
        let bon = format!("Type = 41\r\nSérie = 00 01 E2 40\r\nTable de calibration :\r\n{}\r\n\r\nfin", corps.join("   "));
        let r = lire_sauvegarde(&bon).unwrap();
        assert_eq!((r.type_module, r.serie, r.table.len(), r.table[39]), (0x41, vec![0, 1, 0xE2, 0x40], 40, 936));
        for (avant, apres) in [("  936", "    ?"), ("05 =", "06 ="), ("Type = 41", "Type = 42"), ("Série = 00 ", "Série = ")] {
            assert_eq!(lire_sauvegarde(&bon.replacen(avant, apres, 1)), None, "{avant}");
        }
    }
}
