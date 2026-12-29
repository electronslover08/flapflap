//! Liaison PC -> contrôleur COTAP-I (RS232 sur le connecteur DB25 « PC RS232 »,
//! 9600 bauds 7E1). Portage de `Liaison` (fia_flapflap.py) sur le trait `Port`.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crate::cotapi::{
    analyser_reponse, hexa, lignes_readback_de, lisible, message_questions, reponse_valide_de, EOT,
    FIFO_EMISSION, NB_MODULES, PAUSE_COMMANDES, SOH,
};
use crate::horloge::Horloge;
use crate::message::{Message, Param};
use crate::msg;
use crate::port::{PiloteRts, Port};
use crate::Journal;

/// Délai de chaque lecture élémentaire (pyserial : timeout=0.05).
const LECTURE: Duration = Duration::from_millis(50);
/// Après un EOT, petit délai pour récupérer un éventuel EOT final isolé.
const APRES_EOT: Duration = Duration::from_millis(20);
/// Durée du BREAK (doc. 0100.054.03 §2.6 ; Palinc_Test §10).
const DUREE_BREAK: Duration = Duration::from_millis(250);
/// Attente après l'ouverture, avant de vider l'entrée.
const APRES_OUVERTURE: Duration = Duration::from_millis(50);

/// Erreur de paramètre (pas une perte de liaison).
pub(crate) fn erreur_protocole(message: Message) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

/// Résultat de `questionner`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Reponses {
    /// Adresse lue dans la première réponse valide.
    pub adresse: Option<String>,
    /// Une réponse par question (« » si aucune réponse valide).
    pub reponses: Vec<String>,
    /// Tous les octets reçus.
    pub brut: Vec<u8>,
}

pub struct Liaison {
    port: Box<dyn Port>,
    horloge: Arc<dyn Horloge>,
    /// Attente d'une réponse complète.
    pub timeout: Duration,
    /// Nombre de modules du tableau : longueur attendue des relectures R1-R4.
    pub modules: usize,
    /// La deuxième ligne des relectures n'est pas lue (`Panneau::une_face`).
    pub une_face: bool,
    verbeux: Arc<AtomicBool>,
    journal: Journal,
    rts: PiloteRts,
}

impl Liaison {
    /// `verbeux` : journal détaillé des octets (modifiable pendant la liaison).
    pub fn new(
        mut port: Box<dyn Port>,
        horloge: Arc<dyn Horloge>,
        timeout: Duration,
        verbeux: Arc<AtomicBool>,
        journal: Journal,
        rts_emission: bool,
    ) -> io::Result<Liaison> {
        let detail = verbeux.load(Ordering::Relaxed).then_some(&journal);
        let rts = PiloteRts::installer(&mut *port, rts_emission, FIFO_EMISSION, detail);
        horloge.attendre(APRES_OUVERTURE);
        port.vider_entree()?;
        Ok(Liaison { port, horloge, timeout, modules: NB_MODULES, une_face: true, verbeux, journal, rts })
    }

    pub fn nom_port(&self) -> String {
        self.port.nom()
    }

    fn verbeux(&self) -> bool {
        self.verbeux.load(Ordering::Relaxed)
    }

    fn detail(&self, m: Message) {
        if self.verbeux() {
            (self.journal)(m);
        }
    }

    /// BREAK de 250 ms : le contrôleur se réinitialise (doc. 0100.054.03 §2.6).
    pub fn envoyer_break(&mut self, attente: Duration) -> io::Result<()> {
        self.break_de(DUREE_BREAK, attente)
    }

    pub(crate) fn break_de(&mut self, duree: Duration, attente: Duration) -> io::Result<()> {
        self.detail(msg!("liaison.break", attente = attente.as_secs_f64().to_string()));
        let horloge = Arc::clone(&self.horloge);
        self.rts.emettre(&mut *self.port, &*horloge, |p| {
            p.break_ligne(true)?;
            horloge.attendre(duree);
            p.break_ligne(false)
        })?;
        self.horloge.attendre(attente);
        self.port.vider_entree()
    }

    pub fn envoyer(&mut self, trame: &[u8]) -> io::Result<()> {
        self.detail(msg!("octets.envoi", trame = lisible(trame)));
        self.detail(msg!("octets.hexa", octets = hexa(trame)));
        self.port.vider_entree()?;
        self.rts.emettre(&mut *self.port, &*self.horloge, |p| p.ecrire(trame))
    }

    /// Envoie une trame, puis lit jusqu'à ce que `complet` accepte les octets
    /// reçus ou que `delai` expire. Rend tout ce qui est arrivé, écho compris.
    pub(crate) fn echanger(&mut self, trame: &[u8], delai: Duration, complet: impl Fn(&[u8]) -> bool) -> io::Result<Vec<u8>> {
        self.envoyer(trame)?;
        let fin = self.horloge.maintenant() + delai;
        let mut buf: Vec<u8> = Vec::new();
        while self.horloge.maintenant() < fin && !complet(&buf) {
            buf.extend(self.port.lire(LECTURE)?);
        }
        let recu: Param = if buf.is_empty() { msg!("octets.rien").into() } else { hexa(&buf).into() };
        self.detail(msg!("octets.reception", trame = recu));
        Ok(buf)
    }

    pub(crate) fn attendre(&self, duree: Duration) {
        self.horloge.attendre(duree);
    }

    /// Lit jusqu'à EOT (réponse complète) ou expiration du délai. Si
    /// l'adaptateur renvoie l'écho de la trame émise (RS485 2 fils), cet écho
    /// est retiré et la lecture continue jusqu'à la vraie réponse.
    pub fn lire_reponse(&mut self, envoye: &[u8]) -> io::Result<Vec<u8>> {
        let fin = self.horloge.maintenant() + self.timeout;
        let mut buf: Vec<u8> = Vec::new();
        let mut echo_retire = false;
        while self.horloge.maintenant() < fin {
            let morceau = self.port.lire(LECTURE)?;
            if morceau.is_empty() {
                continue;
            }
            buf.extend(morceau);
            if !envoye.is_empty() && !echo_retire {
                if buf.starts_with(envoye) {
                    buf.drain(..envoye.len());
                    echo_retire = true;
                    self.detail(msg!("liaison.echo_ignore"));
                } else if envoye.starts_with(&buf) {
                    continue; // écho en cours de réception
                }
            }
            if let Some(debut) = buf.iter().position(|&b| b == SOH) {
                if buf[debut + 1..].contains(&EOT) {
                    self.horloge.attendre(APRES_EOT);
                    buf.extend(self.port.lire(LECTURE)?);
                    break;
                }
            }
        }
        let txt = lisible(&buf);
        let recu: Param = if txt.is_empty() { msg!("octets.rien").into() } else { txt.into() };
        self.detail(msg!("octets.reception", trame = recu));
        Ok(buf)
    }

    /// Pose les questions UNE PAR MESSAGE et vérifie chaque réponse.
    ///
    /// Une réponse absente, tronquée ou invalide est redemandée jusqu'à
    /// `essais` fois ; après cela elle vaut « ». Les commandes (M2, E0...)
    /// partent d'abord, seules. Silence total à la première question : pas de
    /// tableau à cette adresse, un seul essai par question.
    ///
    /// Pourquoi pas toutes les questions dans un message (la doc le permet) :
    /// le contrôleur répond pendant qu'il reçoit encore (§3, « full duplex ») ;
    /// un caractère perdu décalait toutes les réponses suivantes.
    pub fn questionner(&mut self, adresse: u8, questions: &str, essais: u32) -> io::Result<Reponses> {
        let car: Vec<char> = questions.chars().collect();
        let paires: Vec<String> = car.chunks(2).map(|p| p.iter().collect()).collect();
        let est_question = |p: &String| matches!(p.chars().next(), Some('S' | 'R' | 'N'));
        let commandes: String = paires.iter().filter(|p| !est_question(p)).map(String::as_str).collect();
        let liste: Vec<&String> = paires.iter().filter(|p| est_question(p)).collect();
        let mut brut_total = Vec::new();
        if !commandes.is_empty() {
            self.envoyer(&message_questions(adresse, &commandes).map_err(erreur_protocole)?)?;
            self.port.attendre_emission()?;
            self.horloge.attendre(PAUSE_COMMANDES);
        }
        let mut adr: Option<String> = None;
        let mut reponses = Vec::new();
        let mut longueur_r: Option<usize> = None; // longueur des lignes R (1re réponse R valide)
        let mut repondu = false; // le tableau a déjà envoyé quelque chose
        for q in liste {
            let mut valide = String::new();
            let mut precedent: Option<String> = None; // 1re réponse R à confirmer
            let relecture = q.starts_with('R');
            for essai in 1..=essais {
                let trame = message_questions(adresse, q).map_err(erreur_protocole)?;
                self.envoyer(&trame)?;
                let brut = self.lire_reponse(&trame)?;
                brut_total.extend_from_slice(&brut);
                if brut.is_empty() && !repondu {
                    break; // silence total : pas de tableau ici
                }
                repondu = repondu || !brut.is_empty();
                let (a, r) = analyser_reponse(&brut);
                let candidat = r.into_iter().next().unwrap_or_default();
                if reponse_valide_de(self.modules, self.une_face, q, &candidat, longueur_r) {
                    let n = if relecture { lignes_readback_de(self.modules, &candidat, q)[0].chars().count() } else { 0 };
                    // longueur des lignes encore inconnue et différente du nombre
                    // de modules : acceptée seulement si relue à l'identique
                    if relecture
                        && longueur_r.is_none()
                        && n != self.modules
                        && precedent.as_deref() != Some(candidat.as_str())
                    {
                        precedent = Some(candidat);
                        continue;
                    }
                    valide = candidat;
                    if adr.is_none() {
                        adr = a;
                    }
                    if relecture && longueur_r.is_none() {
                        longueur_r = Some(n);
                    }
                    break;
                }
                self.detail(msg!(
                    "liaison.essai",
                    question = q,
                    reponse = &candidat,
                    essai = essai.to_string(),
                    essais = essais.to_string(),
                ));
            }
            reponses.push(valide);
        }
        Ok(Reponses { adresse: adr, reponses, brut: brut_total })
    }
}
