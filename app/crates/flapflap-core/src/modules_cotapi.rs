//! Modules à palettes joints À TRAVERS le contrôleur COTAP-I : même câble et
//! même prise que l'affichage (RS232, DB25, 9600 7E1), carte contrôleur en
//! place. C'est le mode « Cotapi » de Palinc_Test.
//!
//! Source : lecture du code de Palinc_Test.exe. Essayées sur le vrai tableau le
//! 24.12.2026 : lectures 90, 9D, 9E, 9F, mouvements, écriture du type (8D) et
//! de l'adresse (8E), calibration guidée (8B). La table 9C ne s'y lit pas ;
//! 8C et 8F n'ont été essayées qu'au simulateur.
//!
//! ```text
//! trame du module : FF <commande> <adresse> [<valeur>]
//! recodée         : quartet haut + 30, quartet bas + 30, pour chaque octet
//! emballée        : 04 01 12 <COTAPI, 3 chiffres> 14 "F50" 12 "0" <Mux> 02 <recodée> 0A
//! réponse         : 06, puis les octets du module, recodés de même
//! ```
//!
//! Toutes les commandes dont Palinc_Test montre le rôle : lectures, mouvements,
//! et écritures (`Ecriture`) : type, n° de série, adresse, calibration. Une
//! écriture ne part que du service, après sauvegarde et confirmation.
//! Absentes exprès, car leur effet est inconnu : 81 (état), 84 (reset), 88
//! (test interne) et 89 (contrôle).

use std::io;
use std::time::Duration;

use crate::bus_modules::DEBUT;
use crate::cotapi::{hexa, DC2, EOT, ESSAIS_QUESTION, NL, SOH, STX};
use crate::liaison::{erreur_protocole, Liaison};
use crate::message::{Message, Param};
use crate::msg;
use crate::palinc::{positions_par_type, LigneModule};
use crate::panneau::Panneau;

// Série 80/90 : la seule qu'emploie Palinc_Test.
pub const ALLER: u8 = 0x80;
pub const LIRE_POSITION: u8 = 0x90;
pub const LIRE_ETAT: u8 = 0x91;
pub const LIRE_VERSION: u8 = 0x94;
pub const LIRE_CONTROLE: u8 = 0x99;
pub const LIRE_TYPE: u8 = 0x9D;
pub const LIRE_ADRESSE: u8 = 0x9E;
pub const LIRE_SERIE: u8 = 0x9F;
/// Position en impulsions (2 octets, poids fort d'abord).
pub const LIRE_IMPULSIONS: u8 = 0x9A;
pub const LIRE_WIN: u8 = 0x9B;
/// Élément n de la table de calibration : n répété, puis 2 octets.
pub const LIRE_CALIBRATION: u8 = 0x9C;
pub const ZERO: u8 = 0x85;
pub const PAS: u8 = 0x86;
pub const IMPULSION: u8 = 0x87;
/// Bouton [Tourner] de Palinc_Test.
pub const TOURNER: u8 = 0x8A;
/// « La palette visible porte ce numéro » (calibration guidée).
pub const PALETTE_VISIBLE: u8 = 0x8B;
/// Valeur de 8B envoyée par Palinc_Test avant d'écrire la table complète.
pub const OUVRIR_TABLE: u8 = 0x5A;
pub const ECRIRE_CALIBRATION: u8 = 0x8C;
pub const ECRIRE_TYPE: u8 = 0x8D;
pub const ECRIRE_ADRESSE: u8 = 0x8E;
pub const ECRIRE_SERIE: u8 = 0x8F;
/// Lectures permises à l'unité (« Autres fonctions »).
pub const LECTURES: [u8; 10] = [
    LIRE_POSITION, LIRE_ETAT, LIRE_VERSION, LIRE_CONTROLE, LIRE_IMPULSIONS, LIRE_WIN, LIRE_CALIBRATION, LIRE_TYPE,
    LIRE_ADRESSE, LIRE_SERIE,
];

/// Drapeau « palette de plus de 180 mm » du type (41, 42, 43).
pub const TYPE_LARGE: u8 = 0x40;

const DC4: u8 = 0x14;
const ACK: u8 = 0x06;
/// Pas de multiplexeur sur un tableau de quai : Mux 00, soit « 0 ».
const MUX: u8 = b'0';
/// BREAK envoyé par Palinc_Test à [Démarrer] (redémarre le contrôleur).
const DUREE_BREAK: Duration = Duration::from_millis(1200);
const APRES_BREAK: Duration = Duration::from_millis(1000);
/// Palinc lit une seule fois, 300 ms après l'envoi ; ici on lit dès que la
/// réponse est complète, et on attend plus longtemps avant de conclure.
const DELAI_REPONSE: Duration = Duration::from_millis(800);
const ENTRE_MESSAGES: Duration = Duration::from_millis(50);
/// Après une écriture, avant de relire (Palinc_Test : 200 ms).
const APRES_ECRITURE: Duration = Duration::from_millis(500);
/// Calibration guidée : Palinc_Test attend une réponse 20 s au plus, puis
/// encore 2 s et 2,5 s, réponse ou non.
const DELAI_PALETTE: Duration = Duration::from_secs(20);
const APRES_PALETTE: Duration = Duration::from_millis(4500);

/// Adresses parcourues : les 8 modules d'une face, ceux d'une éventuelle
/// seconde face, puis un module neuf.
pub fn adresses_cherchees() -> impl Iterator<Item = u8> {
    (0..=15).chain(std::iter::once(255))
}
/// Le reste des adresses, parcouru seulement si des modules répondent mais qu'il
/// en manque : un mauvais réglage a pu déplacer un module n'importe où.
pub fn autres_adresses() -> impl Iterator<Item = u8> {
    16..=254
}
/// Adresses attendues sur le tableau de Sierre (une face, 8 modules).
pub const ATTENDUES: u8 = 8;

fn longueur(commande: u8) -> usize {
    match commande {
        LIRE_SERIE => 4,
        LIRE_CALIBRATION => 3,
        LIRE_VERSION | LIRE_IMPULSIONS => 2,
        _ => 1,
    }
}

/// Message complet pour une trame de module (`FF` ajouté ici).
pub fn emballer(cotapi: u8, trame: &[u8]) -> Vec<u8> {
    let mut m = vec![EOT, SOH, DC2];
    m.extend(format!("{cotapi:03}").bytes());
    m.push(DC4);
    m.extend(b"F50");
    m.extend([DC2, b'0', MUX, STX]);
    for b in std::iter::once(&DEBUT).chain(trame) {
        m.extend([0x30 + (b >> 4), 0x30 + (b & 0x0F)]);
    }
    m.push(NL);
    m
}

/// Deux caractères 30 à 3F par octet ; None si un caractère sort de la plage.
pub fn decoder(caracteres: &[u8]) -> Option<Vec<u8>> {
    if !caracteres.len().is_multiple_of(2) || !caracteres.iter().all(|c| (0x30..=0x3F).contains(c)) {
        return None;
    }
    Some(caracteres.chunks(2).map(|p| ((p[0] & 0x0F) << 4) | (p[1] & 0x0F)).collect())
}

/// Ce que le PC a reçu après une question à un module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reponse {
    Octets(Vec<u8>),
    /// Rien du tout.
    Rien,
    /// Seulement le message envoyé : adaptateur ou câble, pas le tableau.
    Echo,
    /// `06` seul : le contrôleur répond, pas le module.
    AccuseSeul,
    /// Autre chose, montré tel quel.
    Inattendue(Vec<u8>),
}

impl Reponse {
    pub fn analyser(brut: &[u8], envoye: &[u8], n: usize) -> Reponse {
        if brut.is_empty() {
            return Reponse::Rien;
        }
        let utile = brut.strip_prefix(envoye).unwrap_or(brut);
        if utile.is_empty() {
            return Reponse::Echo;
        }
        let Some(i) = utile.iter().position(|&b| b == ACK) else { return Reponse::Inattendue(brut.to_vec()) };
        let suite = &utile[i + 1..];
        if suite.is_empty() {
            return Reponse::AccuseSeul;
        }
        match suite.get(..2 * n).and_then(decoder) {
            Some(o) => Reponse::Octets(o),
            None => Reponse::Inattendue(brut.to_vec()),
        }
    }

    /// Explication pour l'écran (None : le module a répondu).
    pub fn probleme(&self, adresse: u8) -> Option<Message> {
        let adresse = format!("{adresse:03}");
        match self {
            Reponse::Octets(_) => None,
            Reponse::Rien => Some(msg!("modcot.rien", adresse = adresse)),
            Reponse::Echo => Some(msg!("modcot.echo", adresse = adresse)),
            Reponse::AccuseSeul => Some(msg!("modcot.accuse_seul", adresse = adresse)),
            Reponse::Inattendue(o) => Some(msg!("modcot.inattendue", adresse = adresse, octets = hexa(o))),
        }
    }
}

/// Type en hexadécimal, comme dans la documentation du projet : « 42 (62
/// palettes, plus de 180 mm) ».
pub fn decrire_type(t: Option<u8>) -> Param {
    let Some(t) = t else { return "?".into() };
    let numero = format!("{t:02X}");
    match positions_par_type(t & !TYPE_LARGE) {
        Some(n) if t & TYPE_LARGE != 0 => msg!("modcot.type_large", numero = numero, palettes = n).into(),
        Some(n) => msg!("bus.type", numero = numero, palettes = n).into(),
        None => msg!("bus.type_inconnu", numero = numero).into(),
    }
}

/// Tout ce qui a été lu dans un module (None : pas de réponse valable).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fiche {
    pub adresse: u8,
    pub type_module: Option<u8>,
    pub position: Option<u8>,
    pub serie: Option<Vec<u8>>,
    pub version: Option<Vec<u8>>,
    pub adresse_lue: Option<u8>,
    pub etat: Option<u8>,
    pub controle: Option<u8>,
}

impl Fiche {
    /// N° de série, poids fort d'abord (comme Palinc_Test).
    pub fn serie_decimale(&self) -> String {
        self.serie.as_ref().map_or(String::new(), |s| s.iter().fold(0u64, |v, &b| (v << 8) | u64::from(b)).to_string())
    }

    pub fn ligne(&self) -> LigneModule {
        LigneModule {
            adresse: self.adresse,
            type_texte: decrire_type(self.type_module),
            position: self.position.map_or("?".into(), |p| p.to_string()),
        }
    }

    pub fn message(&self) -> Message {
        let octets = |o: Option<&[u8]>| o.map_or("?".to_owned(), hexa);
        let un = |o: Option<u8>| o.map_or("?".to_owned(), |b| format!("{b:02X}"));
        msg!(
            "modcot.fiche",
            adresse = format!("{:03}", self.adresse),
            description = decrire_type(self.type_module),
            position = self.position.map_or("?".into(), |p| p.to_string()),
            serie = octets(self.serie.as_deref()),
            decimale = if self.serie.is_some() { self.serie_decimale() } else { "?".into() },
            version = octets(self.version.as_deref()),
            lue = self.adresse_lue.map_or("?".into(), |a| format!("{a:03}")),
            etat = un(self.etat),
            controle = un(self.controle),
        )
    }
}

/// Les seules écritures permises.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ecriture {
    Type { adresse: u8, valeur: u8 },
    Adresse { adresse: u8, nouvelle: u8 },
    Serie { adresse: u8, valeur: [u8; 4] },
    /// Calibration guidée : la palette visible porte ce numéro.
    Palette { adresse: u8, numero: u8 },
    /// Préalable à l'écriture de la table de calibration.
    OuvrirTable { adresse: u8 },
    /// Élément n de la table de calibration.
    Element { adresse: u8, n: u8, valeur: u16 },
}

impl Ecriture {
    fn octets(self) -> Vec<u8> {
        match self {
            Ecriture::Type { adresse, valeur } => vec![ECRIRE_TYPE, adresse, valeur],
            Ecriture::Adresse { adresse, nouvelle } => vec![ECRIRE_ADRESSE, adresse, nouvelle],
            Ecriture::Serie { adresse, valeur: [a, b, c, d] } => vec![ECRIRE_SERIE, adresse, a, b, c, d],
            Ecriture::Palette { adresse, numero } => vec![PALETTE_VISIBLE, adresse, numero],
            Ecriture::OuvrirTable { adresse } => vec![PALETTE_VISIBLE, adresse, OUVRIR_TABLE],
            Ecriture::Element { adresse, n, valeur } => {
                let [haut, bas] = valeur.to_be_bytes();
                vec![ECRIRE_CALIBRATION, adresse, n, haut, bas]
            }
        }
    }

    /// Trame du module, `FF` compris.
    pub fn trame(self) -> Vec<u8> {
        std::iter::once(DEBUT).chain(self.octets()).collect()
    }

    /// Message complet envoyé au contrôleur.
    pub fn message(self, cotapi: u8) -> Vec<u8> {
        emballer(cotapi, &self.octets())
    }
}

/// Liaison avec les modules à travers le contrôleur `cotapi`.
pub struct ModulesCotapi {
    liaison: Liaison,
    pub cotapi: u8,
    /// Verrou des écritures en mémoire (type, adresse, série, calibration) :
    /// levé seulement pour le tableau dont le plan d'adressage est prouvé.
    ecritures: bool,
}

impl ModulesCotapi {
    /// Tableau de Sierre : écritures permises.
    pub fn new(liaison: Liaison, cotapi: u8) -> Self {
        ModulesCotapi { liaison, cotapi, ecritures: true }
    }

    /// Tableau donné : écritures refusées, sauf à Sierre.
    pub fn pour(panneau: &Panneau, liaison: Liaison, cotapi: u8) -> Self {
        ModulesCotapi { liaison, cotapi, ecritures: panneau.est_sierre() }
    }

    /// Message pour une trame de module. Dernier contrôle avant le port, quel
    /// que soit l'appelant : une commande d'écriture (8B à 8F) est refusée si le
    /// verrou est mis.
    fn message(&self, trame: &[u8]) -> io::Result<Vec<u8>> {
        if !self.ecritures && trame.first().is_some_and(|c| (PALETTE_VISIBLE..=ECRIRE_SERIE).contains(c)) {
            return Err(erreur_protocole(msg!("panneau.ecriture_bloquee")));
        }
        Ok(emballer(self.cotapi, trame))
    }

    /// Question S3 au contrôleur, comme le bouton [?] de la fenêtre 00 de
    /// Palinc_Test. Ne touche aucun module. (réponse valable, octets reçus)
    pub fn tester_controleur(&mut self) -> io::Result<(Option<String>, Vec<u8>)> {
        let r = self.liaison.questionner(self.cotapi, "S3", ESSAIS_QUESTION)?;
        Ok((r.reponses.into_iter().next().filter(|s| !s.is_empty()), r.brut))
    }

    /// BREAK de 1,2 s, comme [Démarrer] de Palinc_Test.
    pub fn redemarrer_controleur(&mut self) -> io::Result<()> {
        self.liaison.break_de(DUREE_BREAK, APRES_BREAK)
    }

    pub fn lecture(&mut self, commande: u8, adresse: u8) -> io::Result<Reponse> {
        self.question(&[commande, adresse])
    }

    pub fn question(&mut self, trame: &[u8]) -> io::Result<Reponse> {
        self.question_en(trame, DELAI_REPONSE)
    }

    fn question_en(&mut self, trame: &[u8], delai: Duration) -> io::Result<Reponse> {
        let n = longueur(trame[0]);
        let envoye = self.message(trame)?;
        let complet = |brut: &[u8]| matches!(Reponse::analyser(brut, &envoye, n), Reponse::Octets(_));
        let brut = self.liaison.echanger(&envoye, delai, complet)?;
        self.liaison.attendre(ENTRE_MESSAGES);
        Ok(Reponse::analyser(&brut, &envoye, n))
    }

    fn octets(&mut self, commande: u8, adresse: u8) -> io::Result<Option<Vec<u8>>> {
        Ok(match self.lecture(commande, adresse)? {
            Reponse::Octets(o) => Some(o),
            _ => None,
        })
    }

    fn octet(&mut self, commande: u8, adresse: u8) -> io::Result<Option<u8>> {
        Ok(self.octets(commande, adresse)?.map(|o| o[0]))
    }

    /// Lit un module en entier. Type puis position servent d'appel : sans
    /// réponse aux deux, le module est déclaré muet, avec la réponse la plus
    /// parlante des deux essais.
    pub fn lire_module(&mut self, adresse: u8) -> io::Result<Result<Fiche, Reponse>> {
        let premier = self.lecture(LIRE_TYPE, adresse)?;
        let second = self.lecture(LIRE_POSITION, adresse)?;
        let valeur = |r: &Reponse| match r {
            Reponse::Octets(o) => Some(o[0]),
            _ => None,
        };
        let (type_module, position) = (valeur(&premier), valeur(&second));
        if type_module.is_none() && position.is_none() {
            return Ok(Err(if premier == Reponse::Rien { second } else { premier }));
        }
        Ok(Ok(Fiche {
            adresse,
            type_module,
            position,
            serie: self.octets(LIRE_SERIE, adresse)?,
            version: self.octets(LIRE_VERSION, adresse)?,
            adresse_lue: self.octet(LIRE_ADRESSE, adresse)?,
            etat: self.octet(LIRE_ETAT, adresse)?,
            controle: self.octet(LIRE_CONTROLE, adresse)?,
        }))
    }

    /// Relit un module après une écriture : trois essais, car une lecture est
    /// sans effet et le module peut être occupé.
    pub fn relire(&mut self, adresse: u8) -> io::Result<Option<Fiche>> {
        for _ in 0..3 {
            if let Ok(f) = self.lire_module(adresse)? {
                return Ok(Some(f));
            }
        }
        Ok(None)
    }

    /// Table de calibration, éléments 0 à n - 1 (None : pas de réponse). Trois
    /// silences de suite arrêtent la lecture.
    pub fn lire_calibration(&mut self, adresse: u8, n: u8) -> io::Result<Vec<Option<u16>>> {
        let mut table = Vec::new();
        for i in 0..n {
            table.push(self.lire_element(adresse, i)?);
            if table.len() >= 3 && table.iter().rev().take(3).all(Option::is_none) {
                break;
            }
        }
        Ok(table)
    }

    fn lire_element(&mut self, adresse: u8, n: u8) -> io::Result<Option<u16>> {
        Ok(match self.question(&[LIRE_CALIBRATION, adresse, n])? {
            Reponse::Octets(o) if o[0] == n => Some(u16::from_be_bytes([o[1], o[2]])),
            _ => None,
        })
    }

    /// Écrit la table entière comme Palinc_Test : `8B adr 5A`, puis chaque
    /// élément suivi de sa relecture. Au premier écart : (élément, valeur lue).
    /// Palinc_Test ne lance cette boucle qu'en liaison directe, mais ses
    /// commandes à l'unité existent aussi à travers le contrôleur.
    pub fn ecrire_table(&mut self, adresse: u8, table: &[u16]) -> io::Result<Result<(), (u8, Option<u16>)>> {
        self.ecrire(Ecriture::OuvrirTable { adresse })?;
        for (n, &valeur) in (0u8..).zip(table) {
            let envoye = self.message(&Ecriture::Element { adresse, n, valeur }.octets())?;
            self.liaison.echanger(&envoye, Duration::from_millis(100), |b| b.contains(&ACK))?;
            self.liaison.attendre(ENTRE_MESSAGES);
            let mut lu = None;
            for _ in 0..3 {
                lu = self.lire_element(adresse, n)?;
                if lu.is_some() {
                    break;
                }
            }
            if lu != Some(valeur) {
                return Ok(Err((n, lu)));
            }
        }
        Ok(Ok(()))
    }

    /// Calibration guidée : « la palette visible porte ce numéro ». Le module
    /// tourne puis répond un octet ; un silence n'arrête pas Palinc_Test.
    pub fn enregistrer_palette(&mut self, adresse: u8, numero: u8) -> io::Result<Reponse> {
        let r = self.question_en(&Ecriture::Palette { adresse, numero }.octets(), DELAI_PALETTE)?;
        self.liaison.attendre(APRES_PALETTE);
        Ok(r)
    }

    /// Mouvement sans réglage : `ZERO`, `PAS`, `IMPULSION` ou `TOURNER`.
    pub fn bouger(&mut self, commande: u8, adresse: u8) -> io::Result<Vec<u8>> {
        let envoye = self.message(&[commande, adresse])?;
        let recu = self.liaison.echanger(&envoye, Duration::from_millis(100), |b| b.contains(&ACK))?;
        self.liaison.attendre(ENTRE_MESSAGES);
        Ok(recu)
    }

    pub fn attendre(&self, duree: Duration) {
        self.liaison.attendre(duree);
    }

    pub fn lire_position(&mut self, adresse: u8) -> io::Result<Option<u8>> {
        self.octet(LIRE_POSITION, adresse)
    }

    /// (position en impulsions, WIN), pour la sauvegarde.
    pub fn lire_reperes(&mut self, adresse: u8) -> io::Result<(Option<u16>, Option<u8>)> {
        let p = self.octets(LIRE_IMPULSIONS, adresse)?.map(|o| u16::from_be_bytes([o[0], o[1]]));
        Ok((p, self.octet(LIRE_WIN, adresse)?))
    }

    /// Écrit une fois, sans répétition : c'est la relecture qui dit si le
    /// module a obéi. Rend ce qui est revenu (Palinc_Test ne le lit pas).
    pub fn ecrire(&mut self, e: Ecriture) -> io::Result<Vec<u8>> {
        let envoye = self.message(&e.octets())?;
        let recu = self.liaison.echanger(&envoye, Duration::from_millis(300), |b| b.contains(&ACK))?;
        self.liaison.attendre(APRES_ECRITURE);
        Ok(recu)
    }

    /// Déplace la palette (`80`, sans effet durable). Palinc n'attend aucune
    /// réponse : ce qui arrive est rendu tel quel.
    pub fn aller(&mut self, adresse: u8, position: u8) -> io::Result<Vec<u8>> {
        let envoye = self.message(&[ALLER, adresse, position])?;
        self.liaison.echanger(&envoye, Duration::from_millis(300), |b| b.contains(&ACK))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Exemple : type du module 255, COTAPI 020, Mux 00.
    #[test]
    fn emballage_de_la_documentation() {
        assert_eq!(
            hexa(&emballer(20, &[LIRE_TYPE, 0xFF])),
            "04 01 12 30 32 30 14 46 35 30 12 30 30 02 3F 3F 39 3D 3F 3F 0A"
        );
        // 7 bits suffisent : la liaison est en 7E1
        assert!(emballer(255, &[0xFF, 0x80, 0x9F]).iter().all(|b| *b < 0x80));
    }

    #[test]
    fn reponses() {
        let e = emballer(20, &[LIRE_TYPE, 7]);
        let avec_echo: Vec<u8> = e.iter().copied().chain([0x06, 0x34, 0x32]).collect();
        assert_eq!(Reponse::analyser(b"\x0642", &e, 1), Reponse::Octets(vec![0x42]));
        assert_eq!(Reponse::analyser(&avec_echo, &e, 1), Reponse::Octets(vec![0x42]));
        assert_eq!(Reponse::analyser(b"\x06?>01", &e, 2), Reponse::Octets(vec![0xFE, 0x01]));
        assert_eq!(Reponse::analyser(b"", &e, 1), Reponse::Rien);
        assert_eq!(Reponse::analyser(&e, &e, 1), Reponse::Echo);
        assert_eq!(Reponse::analyser(b"\x06", &e, 1), Reponse::AccuseSeul);
        for faux in [&b"\x15"[..], b"\x064", b"\x06ab"] {
            assert_eq!(Reponse::analyser(faux, &e, 1), Reponse::Inattendue(faux.to_vec()));
        }
    }

    #[test]
    fn types_larges_et_serie() {
        assert_eq!(decrire_type(Some(0x42)).to_string(), "42 (62 palettes, plus de 180 mm)");
        assert_eq!(decrire_type(Some(0x01)).to_string(), "01 (40 palettes)");
        assert_eq!(decrire_type(Some(0x12)).to_string(), "12 (inconnu)");
        let f = Fiche { serie: Some(vec![0x00, 0x3F, 0x27, 0x17]), ..Fiche::default() };
        assert_eq!(f.serie_decimale(), "4138775");
    }
}
