//! Codes que le contrôleur rend dans R2 et R3 autrement qu'il ne les a reçus.
//!
//! Constaté le 24.12.2026 à Sierre : `Z` (palette 25, module à 40 palettes)
//! revient `&`. Ceux qu'on connaît sont dans les tables (`codes_40_relus`) ; les
//! autres s'apprennent. R3 est la mémoire de ce que le contrôleur vient de
//! recevoir, écrite avec ses propres codes : comparée à l'envoi, module par
//! module, elle donne la palette de chaque code inconnu. Rien n'est supposé.

use std::collections::BTreeMap;

use crate::cotapi::{code_palette, position_depuis_code};
use crate::message::Message;
use crate::msg;
use crate::panneau::Panneau;
use crate::tables::{tables, POSITION_ABSENTE};

/// Codes appris : (palettes du module, code rendu) -> palette. Un code des
/// tables n'y entre jamais.
#[derive(Debug, Default)]
pub struct CodesRelus(BTreeMap<(usize, char), usize>);

impl CodesRelus {
    /// Compare R3 (une ligne) aux positions envoyées et retient les codes
    /// inconnus. `Ok` : un message par code appris, à écrire une fois.
    /// `Err` : le même code pour deux palettes, rien n'est appris.
    ///
    /// Rien non plus si un code connu contredit l'envoi (le contrôleur a autre
    /// chose en mémoire : redémarrage, bouton de test, autre ordinateur), ni si
    /// plus de la moitié des modules ont un code inconnu.
    pub fn apprendre(&mut self, panneau: &Panneau, envoyees: &[i32], r3: &str) -> Result<Vec<Message>, Message> {
        let t = tables();
        let codes: Vec<char> = r3.chars().collect();
        if codes.len() != panneau.modules.len() || envoyees.len() != codes.len() {
            return Ok(Vec::new());
        }
        let mut nouveaux: BTreeMap<(usize, char), usize> = BTreeMap::new();
        let mut inconnus = 0;
        let mut contredit = None;
        for ((m, &envoyee), &code) in panneau.modules.iter().zip(envoyees).zip(&codes) {
            if envoyee == POSITION_ABSENTE {
                if code == t.absent {
                    continue;
                }
                return Ok(Vec::new());
            }
            let Ok(envoyee) = usize::try_from(envoyee) else { return Ok(Vec::new()) };
            if let Some(connue) = position_depuis_code(m.positions, code) {
                if connue == envoyee {
                    continue;
                }
                return Ok(Vec::new());
            }
            if code == t.non_relu {
                continue; // « pas relu » dans R2 : jamais le code d'une palette
            }
            let cle = (m.positions, code);
            let appris = self.0.get(&cle).copied();
            inconnus += usize::from(appris.is_none()); // des modules, pas des codes
            if let Some(autre) = appris.or_else(|| nouveaux.get(&cle).copied()) {
                if autre != envoyee {
                    contredit = Some(msg!(
                        "service.code_contredit",
                        code = code.to_string(),
                        hexa = format!("{:02X}", code as u32),
                        a = autre,
                        b = envoyee,
                        positions = m.positions,
                    ));
                }
                continue;
            }
            nouveaux.insert(cle, envoyee);
        }
        if let Some(m) = contredit {
            return Err(m); // après la boucle : un code connu qui contredit l'envoi l'explique déjà
        }
        if 2 * inconnus > codes.len() {
            return Ok(Vec::new());
        }
        let messages = nouveaux.iter().map(|(&(positions, code), &position)| {
            msg!(
                "service.code_appris",
                code = code.to_string(),
                hexa = format!("{:02X}", code as u32),
                position = position,
                positions = positions,
                envoye = code_palette(positions, position as i32).map(String::from).unwrap_or_default(),
            )
        });
        let messages = messages.collect();
        self.0.append(&mut nouveaux);
        Ok(messages)
    }

    /// Remplace les codes appris d'une relecture R2 ou R3 par ceux des tables.
    /// Un code des tables garde son sens. « @ » aussi (module absent), si c'est
    /// ce qui a été envoyé à ce module.
    pub fn traduire(&self, panneau: &Panneau, envoyees: Option<&[i32]>, lignes: &[String]) -> String {
        let absent = tables().absent;
        let traduites = lignes.iter().enumerate().map(|(face, ligne)| {
            if ligne.chars().count() != panneau.modules.len() || ligne.chars().all(|c| c == absent) {
                return ligne.clone();
            }
            let modules = panneau.modules.iter().enumerate().zip(ligne.chars());
            modules
                .map(|((i, m), code)| {
                    // seule la première face est envoyée : l'autre peut manquer
                    let absent_voulu = face > 0 || envoyees.is_some_and(|e| e.get(i) == Some(&POSITION_ABSENTE));
                    if position_depuis_code(m.positions, code).is_some() || code == absent && absent_voulu {
                        return code;
                    }
                    let appris = self.0.get(&(m.positions, code)).and_then(|&p| code_palette(m.positions, p as i32).ok());
                    appris.unwrap_or(code)
                })
                .collect()
        });
        traduites.collect::<Vec<String>>().join("\n")
    }

    pub fn est_vide(&self) -> bool {
        self.0.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Catégorie 29, remarque 5, le reste au bleu.
    const ENVOI: [i32; 8] = [39, 61, 39, 29, 61, 5, 61, 61];

    fn lignes(l: &[&str]) -> Vec<String> {
        l.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn un_code_pour_deux_palettes_n_apprend_rien() {
        let p = Panneau::sierre();
        let mut c = CodesRelus::default();
        assert!(c.apprendre(p, &ENVOI, "   ? ?  ").is_err());
        assert!(c.est_vide());
        // déjà appris : le premier sens reste
        assert_eq!(c.apprendre(p, &ENVOI, "   ? &  ").unwrap().len(), 1);
        assert!(c.apprendre(p, &ENVOI, "   ? ?  ").is_err());
        assert_eq!(c.traduire(p, None, &lignes(&["   ? &  "])), "   > &  ");
        // un code connu qui contredit l'envoi l'explique déjà : pas d'alerte
        assert_eq!(c.apprendre(p, &ENVOI, "A  ? ?  "), Ok(Vec::new()));
    }

    #[test]
    fn appris_par_type_de_module() {
        let p = Panneau::sierre();
        let mut c = CodesRelus::default();
        assert_eq!(c.apprendre(p, &ENVOI, "   a &  ").unwrap().len(), 1);
        // heure et retard ont 40 palettes : « a » y reste inconnu
        assert_eq!(c.traduire(p, None, &lignes(&["aaaa&&  "])), "a>a>&&  ");
    }

    /// « @ » veut dire « module absent » : appris pour une palette, il garde ce
    /// sens pour un module envoyé absent, et sur une face que rien n'envoie.
    #[test]
    fn arobase_garde_son_sens_de_module_absent() {
        let p = Panneau::sierre();
        let mut c = CodesRelus::default();
        let mut envoi = ENVOI;
        envoi[7] = POSITION_ABSENTE;
        assert_eq!(c.apprendre(p, &envoi, "   @ & @").unwrap().len(), 1);
        assert_eq!(c.traduire(p, Some(&envoi), &lignes(&["   @ & @", "   @   @"])), "   > & @\n   @   @");
        assert_eq!(c.traduire(p, None, &lignes(&["@@@@@@@@"])), "@@@@@@@@");
        // module envoyé absent, autre code rendu : rien à en tirer
        let mut c = CodesRelus::default();
        assert_eq!(c.apprendre(p, &envoi, "   ? & ?"), Ok(Vec::new()));
        assert!(c.est_vide());
    }

    #[test]
    fn longueur_inattendue_ignoree() {
        let p = Panneau::sierre();
        let mut c = CodesRelus::default();
        assert_eq!(c.apprendre(p, &ENVOI, "   ? & "), Ok(Vec::new()));
        c.apprendre(p, &ENVOI, "   ? &  ").unwrap();
        assert_eq!(c.traduire(p, None, &lignes(&["   ?"])), "   ?");
    }
}
