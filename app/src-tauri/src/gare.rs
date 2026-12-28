//! « Comme en gare » : suit l'horaire de la voie choisie et envoie les trains
//! au tableau par `Service::executer_suivi`.
//!
//! Un fil (`gare`) tient le suivi : [`Moteur::pas`] toutes les 250 ms. La
//! lecture de l'horaire, la file et la composition sont dans
//! `flapflap_core::horaire` ; ici, le réseau, les envois et l'état montré par
//! l'interface (événement `gare`).
//!
//! - Aucune requête avant `gare_demarrer`, aucune après l'arrêt. Le réseau ne
//!   fait jamais attendre le fil : une réponse arrive comme un ordre.
//! - Tableau non connecté : aperçu. Se connecter envoie le train courant ;
//!   toute commande manuelle d'affichage, la déconnexion, un autre tableau et la
//!   mise à jour de l'application arrêtent le suivi (`Service::jeton`).
//! - Le tableau est repris au service à chaque pas : ses palettes obsolètes
//!   peuvent changer pendant le suivi.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use flapflap_core::horaire::{composer, lire_date, Cible, Composee, Demande, Entree, Nouvelle, PhaseGare, Suivi, TrainGare};
use flapflap_core::message::Message;
use flapflap_core::msg;
use flapflap_core::panneau::{PaletteVisee, Panneau};
use flapflap_core::service::{Cible as Liaison, GenreEnvoi, Operation, Service, Sortie};
use flapflap_core::Niveau;
use reqwest::{Client, Url};
use serde::Serialize;
use tauri::State;

use crate::commandes::bloquant;

const ADRESSE: &str = "https://transport.opendata.ch/v1/";
/// Nom envoyé au service, qui le garde 30 jours : celui de
/// l'application et sa version. Dit dans `confidentialite.intro`.
const PROGRAMME: &str = concat!("FlapFlap/", env!("CARGO_PKG_VERSION"));
/// Requête entière, lecture comprise.
const DELAI_REPONSE: Duration = Duration::from_secs(15);
/// 300 départs de Zürich HB font 226 Ko.
const TAILLE_MAX: usize = 2 << 20;
/// Une commande manuelle arrête le suivi dans ce délai.
const PAS: Duration = Duration::from_millis(250);
/// Après un envoi refusé, en secondes : ni silence, ni journal inondé.
const NOUVEL_ESSAI: i64 = 10;
/// Écart entre l'horloge du PC et celle du serveur, en secondes, au-delà duquel
/// l'utilisateur est averti : l'horaire est à la minute.
const ECART_HORLOGE: i64 = 60;

// ------------------------------------------------------------ état
/// État du suivi (événement `gare`, commande `gare_etat`).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct EtatGare {
    pub actif: bool,
    pub phase: PhaseGare,
    pub voie: Option<String>,
    pub train: Option<TrainGare>,
    /// Ce que le tableau montre, ou montrerait.
    pub positions: Option<Vec<i32>>,
    /// Faux : aperçu, `positions` n'est pas (encore) parti au tableau.
    pub envoye: bool,
    pub manques: Vec<Message>,
    pub obsoletes: Vec<PaletteVisee>,
    /// Dernière réponse valable et prochaine requête, en ms depuis 1970.
    pub derniere: Option<i64>,
    pub prochaine: Option<i64>,
    /// Pourquoi rien n'est affiché ou envoyé, ou raison de l'arrêt.
    pub message: Option<Message>,
    /// Horloge du PC fausse de plus d'une minute : le suivi continue, décalé.
    pub horloge: Option<Message>,
}

// ------------------------------------------------------------ réseau
/// Corps d'une réponse, et heure du serveur s'il la donne.
#[derive(Clone, Debug)]
pub struct Recue {
    corps: Vec<u8>,
    /// En-tête `Date`, en secondes depuis 1970. Vérifié le 28.12.2026 : l'heure
    /// de la réponse même, sans copie gardée en route (ni `Age` ni cache).
    date: Option<i64>,
}

type Reponse = Result<Recue, Message>;
type Rendre = Box<dyn FnOnce(Reponse) + Send>;

/// D'où viennent les réponses : le réseau, un enregistrement ou un test.
pub trait Source: Send {
    /// Rend la main tout de suite ; `rendre` est appelé une fois, plus tard et
    /// de n'importe quel fil.
    fn demander(&self, id_api: u32, demande: &Demande, rendre: Rendre);
}

/// `transport.opendata.ch`, sans clé ni compte.
#[derive(Default)]
pub struct Horaire {
    client: Mutex<Option<Client>>,
}

/// La cause la plus profonde : « Hôte inconnu », pas « error sending request ».
fn erreur_reseau(e: reqwest::Error) -> Message {
    let e = e.without_url();
    let mut cause: &dyn std::error::Error = &e;
    while let Some(c) = cause.source() {
        cause = c;
    }
    msg!("gare.erreur.reseau", erreur = cause.to_string())
}

fn adresse(id_api: u32, demande: &Demande) -> Url {
    let mut url = Url::parse(ADRESSE).and_then(|u| u.join(demande.chemin())).expect("adresse constante");
    url.query_pairs_mut().extend_pairs(demande.parametres(id_api));
    url
}

async fn lire(client: Client, url: Url) -> Reponse {
    let mut reponse = client.get(url).send().await.map_err(erreur_reseau)?;
    if !reponse.status().is_success() {
        return Err(msg!("gare.erreur.http", code = reponse.status().as_u16()));
    }
    let date = reponse.headers().get(reqwest::header::DATE).and_then(|d| lire_date(d.to_str().ok()?));
    let mut corps = Vec::new();
    while let Some(morceau) = reponse.chunk().await.map_err(erreur_reseau)? {
        if corps.len() + morceau.len() > TAILLE_MAX {
            return Err(msg!("gare.erreur.taille"));
        }
        corps.extend_from_slice(&morceau);
    }
    Ok(Recue { corps, date })
}

impl Horaire {
    fn client(&self) -> Result<Client, Message> {
        let mut client = self.client.lock().unwrap_or_else(PoisonError::into_inner);
        if client.is_none() {
            let neuf = Client::builder()
                .user_agent(PROGRAMME)
                .timeout(DELAI_REPONSE)
                .https_only(true)
                .redirect(reqwest::redirect::Policy::none())
                .build();
            *client = Some(neuf.map_err(erreur_reseau)?);
        }
        Ok(client.clone().expect("créé juste au-dessus"))
    }
}

impl Source for Horaire {
    fn demander(&self, id_api: u32, demande: &Demande, rendre: Rendre) {
        let url = adresse(id_api, demande);
        match self.client() {
            Ok(client) => drop(tauri::async_runtime::spawn(async move { rendre(lire(client, url).await) })),
            Err(e) => rendre(Err(e)),
        }
    }
}

// ------------------------------------------------------------ captures d'écran
macro_rules! enregistre {
    ($nom:literal) => {
        include_str!(concat!("../../donnees-test/horaire/", $nom, ".json"))
    };
}

/// `--capture` : réponse enregistrée de Sierre et heure fixe, jamais de réseau.
/// Le nom du scénario choisit le cas par le mot qu'il contient. Le train est
/// affiché 2 s après le clic (arrivées comprises), la panne arrive au bout de 5 s.
#[derive(Clone)]
pub struct Enregistrement {
    departs: &'static str,
    arrivees: &'static str,
    heure: i64,
    /// Après la première réponse, l'horaire ne répond plus.
    panne: bool,
    /// Heure du serveur, si l'horloge du PC doit être fausse : 13 min de moins.
    date: Option<i64>,
    servies: Arc<AtomicU32>,
    premiere: Arc<OnceLock<Instant>>,
}

const SANS_ARRIVEE: &str = r#"{"station":{"id":"8501509","name":"Sierre/Siders"},"stationboard":[]}"#;

impl Enregistrement {
    pub fn pour(scenario: &str) -> Enregistrement {
        // 28.12.2026, heure suisse
        const A_22H23: i64 = 1_798_492_980;
        const A_22H52: i64 = A_22H23 + 29 * 60;
        let cas = [
            ("a-l-heure", enregistre!("sierre_a_l_heure_modifie"), SANS_ARRIVEE, A_22H23),
            ("retard", enregistre!("sierre_retard_25min_modifie"), SANS_ARRIVEE, A_22H52),
            ("supprime", enregistre!("sierre_suppression_modifie"), SANS_ARRIVEE, A_22H23),
            ("change-de-voie", enregistre!("sierre_changement_voie_modifie"), SANS_ARRIVEE, A_22H23),
            ("aucun-train", enregistre!("sierre_voie_3_sans_train_modifie"), SANS_ARRIVEE, A_22H23),
            (
                "terminus",
                enregistre!("departs_sierre_terminus_voie_3_modifie"),
                enregistre!("arrivees_sierre_terminus_voie_3_modifie"),
                A_22H52,
            ),
        ];
        let (_, departs, arrivees, heure) = cas
            .into_iter()
            .find(|(mot, ..)| scenario.contains(mot))
            .unwrap_or(("", enregistre!("sierre_ir95_2228"), SANS_ARRIVEE, A_22H23));
        Enregistrement {
            departs,
            arrivees,
            heure,
            panne: scenario.contains("hors-ligne"),
            date: scenario.contains("horloge").then_some(heure - 13 * 60),
            servies: Arc::default(),
            premiere: Arc::default(),
        }
    }

    pub fn maintenant(&self) -> i64 {
        self.a(self.premiere.get().map_or(0, |d| d.elapsed().as_secs()))
    }

    /// Heure, `secondes` après la première requête : arrêtée au bout de 5 s, ou
    /// avancée à la requête suivante si elle doit échouer.
    fn a(&self, secondes: u64) -> i64 {
        self.heure + if self.panne && secondes >= 5 { 60 } else { secondes.min(5) as i64 }
    }
}

impl Source for Enregistrement {
    fn demander(&self, _id_api: u32, demande: &Demande, rendre: Rendre) {
        self.premiere.get_or_init(Instant::now);
        let corps = match demande {
            Demande::Departs { .. } if self.panne && self.servies.fetch_add(1, Ordering::Relaxed) > 0 => {
                return rendre(Err(msg!("gare.erreur.http", code = 503)));
            }
            Demande::Departs { .. } => self.departs,
            Demande::Arrivees { .. } => self.arrivees,
            Demande::Parcours(_) => r#"{"trips":[]}"#,
        };
        rendre(Ok(Recue { corps: corps.into(), date: self.date }));
    }
}

// ------------------------------------------------------------ moteur
type Retour = Sender<Result<EtatGare, Message>>;

enum Ordre {
    Demarrer { voie: String, bini: bool, retour: Retour },
    Regler { bini: bool, retour: Retour },
    Arreter { retour: Option<Retour> },
    Recu { numero: u64, reponse: Reponse },
}

/// Ce dont le moteur dépend.
pub struct Config {
    pub service: Arc<Service>,
    pub source: Box<dyn Source>,
    /// Secondes depuis 1970, UTC.
    pub maintenant: Box<dyn Fn() -> i64 + Send>,
    /// Journal de l'interface.
    pub sortie: Arc<dyn Sortie>,
    /// Événement `gare`.
    pub publier: Box<dyn Fn(&EtatGare) + Send>,
}

/// Suivi demandé par l'utilisateur.
struct Session {
    jeton: u64,
    /// Tableau suivi (`Panneau::id`).
    panneau: String,
    /// Case « BINI automatique au terminus ».
    bini: bool,
}

/// Adresse du tableau, sorte d'envoi, positions.
type Affichage = (u8, GenreEnvoi, Vec<i32>);

struct Moteur {
    cfg: Config,
    /// Pour les réponses du réseau.
    tx: Sender<Ordre>,
    etat: Arc<Mutex<EtatGare>>,
    session: Option<Session>,
    /// Gardé après l'arrêt : un nouveau départ dans la minute s'en sert.
    suivi: Option<(u32, Suivi)>,
    /// Numéro de la dernière requête ; une réponse plus ancienne est ignorée.
    numero: u64,
    /// Dernier affichage parti sur cette liaison.
    envoye: Option<Affichage>,
    /// Affichage refusé, pourquoi, et heure du prochain essai.
    refuse: Option<(Affichage, Message, i64)>,
    /// Déjà écrits au journal : le train et ses manques, BINI impossible.
    annonce: Option<(Entree, Vec<Message>)>,
    raison_bini: Option<Message>,
    /// Avance de l'horloge du PC sur le serveur, en secondes, à la dernière
    /// réponse de ce suivi.
    ecart: i64,
    /// Écart déjà écrit au journal pendant ce suivi.
    ecart_annonce: bool,
}

impl Moteur {
    fn new(cfg: Config, tx: Sender<Ordre>, etat: Arc<Mutex<EtatGare>>) -> Moteur {
        Moteur {
            cfg,
            tx,
            etat,
            session: None,
            suivi: None,
            numero: 0,
            envoye: None,
            refuse: None,
            annonce: None,
            raison_bini: None,
            ecart: 0,
            ecart_annonce: false,
        }
    }

    fn boucle(&mut self, rx: &Receiver<Ordre>) {
        loop {
            let ordre = if self.session.is_some() { rx.recv_timeout(PAS) } else { rx.recv().map_err(RecvTimeoutError::from) };
            match ordre {
                Ok(o) => self.traiter(o),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            self.pas();
        }
    }

    fn journal(&self, message: Message, niveau: Niveau) {
        self.cfg.sortie.journal(&message, niveau);
    }

    fn etat(&self) -> EtatGare {
        self.etat.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn publier(&self, nouvel: EtatGare) {
        let mut etat = self.etat.lock().unwrap_or_else(PoisonError::into_inner);
        if *etat != nouvel {
            *etat = nouvel.clone();
            drop(etat);
            (self.cfg.publier)(&nouvel);
        }
    }

    fn traiter(&mut self, ordre: Ordre) {
        // l'interface a pu se fermer entre-temps : personne n'attend plus
        let repondre = |retour: Retour, r| drop(retour.send(r));
        match ordre {
            Ordre::Demarrer { voie, bini, retour } => {
                let r = self.demarrer(voie.trim(), bini).map(|()| self.etat());
                repondre(retour, r);
            }
            Ordre::Regler { bini, retour } => {
                if let Some(s) = &mut self.session {
                    s.bini = bini;
                    self.pas();
                }
                repondre(retour, Ok(self.etat()));
            }
            Ordre::Arreter { retour } => {
                if self.session.is_some() {
                    self.arreter(msg!("gare.arrete"), Niveau::Info);
                }
                if let Some(retour) = retour {
                    repondre(retour, Ok(self.etat()));
                }
            }
            Ordre::Recu { numero, reponse } => self.recevoir(numero, reponse),
        }
    }

    fn demarrer(&mut self, voie: &str, bini: bool) -> Result<(), Message> {
        let jeton = self.cfg.service.jeton();
        if let Some(raison) = self.cfg.service.blocage() {
            return Err(raison);
        }
        let panneau = self.cfg.service.panneau();
        if !panneau.textes_connus() {
            return Err(msg!("gare.erreur.sans_textes"));
        }
        let id = panneau.id_api.ok_or_else(|| msg!("gare.erreur.sans_api"))?;
        if voie.is_empty() {
            return Err(msg!("gare.erreur.sans_voie"));
        }
        let maintenant = (self.cfg.maintenant)();
        let possible = bini && panneau.raison_bini().is_none();
        let suivi = match self.suivi.take() {
            Some((ancien, s)) if ancien == id => s.reprendre(id, voie, possible, maintenant),
            _ => Suivi::new(id, voie, possible, maintenant),
        };
        if !suivi.en_attente() {
            self.numero += 1; // une réponse à l'ancien suivi ne le concerne pas
        }
        self.suivi = Some((id, suivi));
        self.session = Some(Session { jeton, panneau: panneau.id.clone(), bini });
        (self.refuse, self.annonce, self.raison_bini) = (None, None, None);
        (self.ecart, self.ecart_annonce) = (0, false);
        self.journal(msg!("gare.actif", panneau = panneau.nom()), Niveau::Info);
        self.pas();
        Ok(())
    }

    fn arreter(&mut self, raison: Message, niveau: Niveau) {
        self.session = None;
        self.envoye = None;
        self.cfg.service.liberer_suivi();
        self.journal(raison.clone(), niveau);
        self.publier(EtatGare { message: Some(raison), ..EtatGare::default() });
    }

    fn recevoir(&mut self, numero: u64, reponse: Reponse) {
        let Some((_, suivi)) = self.suivi.as_mut().filter(|_| numero == self.numero) else { return };
        let maintenant = (self.cfg.maintenant)();
        if let Ok(Recue { date: Some(date), .. }) = &reponse {
            self.ecart = maintenant - date;
        }
        let nouvelle = suivi.recevoir(maintenant, reponse.as_ref().map(|r| r.corps.as_slice()).map_err(Message::clone));
        if self.session.is_none() {
            return; // arrêté pendant la requête : gardée pour un nouveau départ
        }
        match nouvelle {
            Nouvelle::Rien => {}
            Nouvelle::HorsLigne(raison) => self.journal(raison, Niveau::Alerte),
            Nouvelle::Reprise => self.journal(msg!("gare.reprise"), Niveau::Ok),
            Nouvelle::GareInconnue => {
                self.suivi = None;
                self.arreter(msg!("gare.erreur.sans_api"), Niveau::Erreur);
            }
        }
    }

    /// Un tour : requête due, affichage voulu, envoi, état.
    fn pas(&mut self) {
        let maintenant = (self.cfg.maintenant)();
        if self.suivi.as_ref().is_some_and(|(_, s)| s.sans_reponse(maintenant)) {
            self.numero += 1; // si elle arrive encore, elle ne compte plus
            self.recevoir(self.numero, Err(msg!("gare.erreur.sans_reponse")));
        }
        let Some(session) = &self.session else { return };
        let panneau = self.cfg.service.panneau();
        // l'`id` : tableau remplacé pendant le démarrage, après la lecture du jeton
        if self.cfg.service.jeton() != session.jeton || panneau.id != session.panneau {
            return self.arreter(msg!("gare.arrete_manuel"), Niveau::Info);
        }
        // BINI est strict : une palette rendue obsolète le retire, même affiché
        let raison_bini = panneau.raison_bini().filter(|_| session.bini);
        let bini = session.bini && raison_bini.is_none();
        let Some((id, suivi)) = &mut self.suivi else { return };
        suivi.regler(bini, maintenant);
        let demande = suivi.demande(maintenant);
        if let Some(d) = &demande {
            self.numero += 1;
            let (numero, tx) = (self.numero, self.tx.clone());
            // fil arrêté : la réponse n'intéresse plus personne
            self.cfg.source.demander(*id, d, Box::new(move |reponse| drop(tx.send(Ordre::Recu { numero, reponse }))));
        }

        let vue = suivi.vue(maintenant);
        let (derniere, prochaine) = suivi.dates();
        let voie = suivi.voie().to_owned();
        // terminus sans BINI possible : dire pourquoi le train suivant est là
        let ignore = suivi.terminus_ignore(maintenant);
        let composee = match (vue.cible, &vue.entree) {
            (Cible::Train, Some(e)) => {
                let c = composer(&panneau, &e.train, &voie, suivi.destination_passee(&e.train));
                Some((GenreEnvoi::Affichage, c))
            }
            (Cible::Bini, _) => panneau.positions_bini().map(|p| (GenreEnvoi::Bini, sans_manque(p))),
            (Cible::Bleu, _) => Some((GenreEnvoi::Bleu, sans_manque(panneau.neutres()))),
            _ => None,
        };
        if self.raison_bini != raison_bini {
            if let Some(raison) = &raison_bini {
                self.journal(raison.clone(), Niveau::Alerte);
            }
            self.raison_bini = raison_bini.clone();
        }
        let manques = composee.as_ref().map(|(_, c)| c.manques.clone()).unwrap_or_default();
        self.annoncer(vue.entree.as_ref(), &manques);

        // adresse changée : le tableau à la nouvelle n'a encore rien reçu
        let adresse = self.cfg.service.adresse();
        let affichage = composee.as_ref().map(|(genre, c)| (adresse, *genre, c.positions.clone()));
        let (envoye, refus) = self.envoyer(affichage, &panneau, maintenant);
        if self.session.is_none() {
            return; // une commande manuelle est passée pendant l'envoi
        }
        let horloge = (self.ecart.abs() > ECART_HORLOGE).then(|| msg!("gare.horloge", minutes = (self.ecart.abs() + 30) / 60));
        if let Some(m) = horloge.as_ref().filter(|_| !self.ecart_annonce) {
            self.journal(m.clone(), Niveau::Alerte);
            self.ecart_annonce = true;
        }
        let (positions, obsoletes) = composee.map(|(_, c)| (c.positions, c.obsoletes)).unzip();
        self.publier(EtatGare {
            actif: true,
            phase: vue.phase,
            voie: Some(voie),
            train: vue.entree.as_ref().map(TrainGare::from),
            positions,
            envoye,
            manques,
            obsoletes: obsoletes.unwrap_or_default(),
            derniere: derniere.map(|t| t * 1000),
            prochaine: Some(prochaine * 1000),
            message: refus.or(raison_bini.filter(|_| ignore)).or(vue.message),
            horloge,
        });
    }

    /// Une ligne au journal par train, et une par information sans palette.
    fn annoncer(&mut self, entree: Option<&Entree>, manques: &[Message]) {
        let Some(e) = entree else {
            self.annonce = None;
            return;
        };
        let ancienne = self.annonce.take();
        let ancienne = ancienne.filter(|(a, _)| (a.terminus, &a.train.numero, a.train.prevu) == (e.terminus, &e.train.numero, e.train.prevu));
        if ancienne.is_none() {
            let t = TrainGare::from(e);
            self.journal(
                if e.terminus {
                    msg!("gare.terminus", ligne = t.nom, heure = t.heure)
                } else {
                    msg!("gare.train", ligne = t.nom, heure = t.heure, destination = t.destination)
                },
                Niveau::Info,
            );
        }
        let deja = ancienne.map(|(_, m)| m).unwrap_or_default();
        for m in manques.iter().filter(|m| !deja.contains(m)) {
            self.journal(m.clone(), Niveau::Alerte);
        }
        self.annonce = Some((e.clone(), manques.to_vec()));
    }

    /// Envoie l'affichage s'il n'est pas déjà sur le tableau. Rend « il y est »
    /// et la raison d'un refus.
    fn envoyer(&mut self, affichage: Option<Affichage>, panneau: &Panneau, maintenant: i64) -> (bool, Option<Message>) {
        let liaison = self.cfg.service.etat();
        if !liaison.connecte || liaison.cible != Some(Liaison::Tableau) {
            // à la prochaine liaison, le tableau peut montrer autre chose
            (self.envoye, self.refuse) = (None, None);
            return (false, None);
        }
        let Some(affichage) = affichage else { return (false, None) };
        if self.envoye.as_ref() == Some(&affichage) {
            return (true, None);
        }
        if !self.cfg.service.est_confirme(panneau) {
            return (false, Some(msg!("panneau.ordre_a_confirmer")));
        }
        // fenêtre bornée des deux côtés : l'horloge du PC peut être reculée
        let attendre = |essai: i64| (essai - NOUVEL_ESSAI..essai).contains(&maintenant);
        if let Some((_, raison, _)) = self.refuse.as_ref().filter(|(a, _, essai)| *a == affichage && attendre(*essai)) {
            return (false, Some(raison.clone()));
        }
        let Some(session) = self.session.as_ref().filter(|_| !liaison.occupe) else { return (false, None) };
        let operation = match affichage.1 {
            // le service relit plus tard (`verification`), sans retenir le port
            GenreEnvoi::Affichage => Operation::Afficher { positions: affichage.2.clone(), verifier: false, delai: 0 },
            GenreEnvoi::Bini => Operation::Bini,
            GenreEnvoi::Bleu => Operation::Effacer,
        };
        match self.cfg.service.executer_suivi(operation, session.jeton) {
            Ok(_) => {
                self.refuse = None;
                self.envoye = Some(affichage);
                (true, None)
            }
            Err(m) if m.cle == "service.occupe" => (false, None),
            Err(m) if m.cle == "gare.arrete_manuel" => {
                self.arreter(m, Niveau::Info);
                (false, None)
            }
            Err(m) => {
                self.envoye = None;
                self.refuse = Some((affichage, m.clone(), maintenant + NOUVEL_ESSAI));
                (false, Some(m))
            }
        }
    }
}

fn sans_manque(positions: Vec<i32>) -> Composee {
    Composee { positions, manques: Vec::new(), obsoletes: Vec::new() }
}

// ------------------------------------------------------------ commandes
/// Accès au fil du suivi.
pub struct Gare {
    tx: Sender<Ordre>,
    etat: Arc<Mutex<EtatGare>>,
}

/// Heure du PC ; le fuseau n'intervient pas.
pub fn maintenant() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

impl Gare {
    pub fn lancer(cfg: Config) -> Gare {
        let (tx, rx) = mpsc::channel();
        let etat = Arc::new(Mutex::new(EtatGare::default()));
        let mut moteur = Moteur::new(cfg, tx.clone(), Arc::clone(&etat));
        std::thread::Builder::new()
            .name("gare".into())
            .spawn(move || moteur.boucle(&rx))
            .expect("impossible de créer le fil du suivi");
        Gare { tx, etat }
    }

    fn ordonner(&self, ordre: impl FnOnce(Retour) -> Ordre) -> Result<EtatGare, Message> {
        let (retour, reponse) = mpsc::channel();
        self.tx.send(ordre(retour)).map_err(|_| msg!("gare.erreur.indisponible"))?;
        reponse.recv().map_err(|_| msg!("gare.erreur.indisponible"))?
    }

    /// Fermeture de la fenêtre : plus de requête ni d'envoi, sans attendre.
    pub fn fermer(&self) {
        let _ = self.tx.send(Ordre::Arreter { retour: None });
    }
}

#[tauri::command]
pub async fn gare_demarrer(gare: State<'_, Arc<Gare>>, voie: String, bini_terminus: bool) -> Result<EtatGare, Message> {
    let gare = Arc::clone(&gare);
    bloquant(move || gare.ordonner(|retour| Ordre::Demarrer { voie, bini: bini_terminus, retour })).await
}

/// Case « BINI automatique au terminus » changée pendant le suivi.
#[tauri::command]
pub async fn gare_regler(gare: State<'_, Arc<Gare>>, bini_terminus: bool) -> Result<EtatGare, Message> {
    let gare = Arc::clone(&gare);
    bloquant(move || gare.ordonner(|retour| Ordre::Regler { bini: bini_terminus, retour })).await
}

#[tauri::command]
pub async fn gare_arreter(gare: State<'_, Arc<Gare>>) -> Result<EtatGare, Message> {
    let gare = Arc::clone(&gare);
    bloquant(move || gare.ordonner(|retour| Ordre::Arreter { retour: Some(retour) })).await
}

#[tauri::command]
pub fn gare_etat(gare: State<'_, Arc<Gare>>) -> EtatGare {
    gare.etat.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use flapflap_core::horloge::{DateHeure, HorlogeVirtuelle};
    use flapflap_core::port::{Format, InfoPort, Port};
    use flapflap_core::service::{
        Config as ConfigService, Envoi, EtatService, EtatVeille, Fabrique, FabriqueSimulee, Parametres, ParametresConnexion, Veille, PORT_SIMULE,
    };
    use flapflap_core::simulateur::Appareil;
    use serde_json::json;
    use std::sync::atomic::AtomicI64;

    #[path = "../../../../crates/flapflap-core/tests/fictif/mod.rs"]
    mod fictif;

    /// 28.12.2026, heure suisse.
    fn a(heure: i64, minute: i64) -> i64 {
        1_798_493_280 + (heure - 22) * 3600 + (minute - 28) * 60
    }

    const IR95: [i32; 8] = [22, 58, 39, 19, 15, 61, 8, 13];
    const IR90: [i32; 8] = [22, 20, 39, 33, 15, 61, 28, 26];
    const BINI: [i32; 8] = [39, 61, 39, 61, 61, 61, 3, 1];
    const BLEU: [i32; 8] = [39, 61, 39, 61, 61, 61, 61, 61];

    #[derive(Default)]
    struct Temoin {
        envois: Mutex<Vec<Envoi>>,
        journal: Mutex<Vec<String>>,
    }

    impl Sortie for Temoin {
        fn journal(&self, m: &Message, _: Niveau) {
            self.journal.lock().unwrap().push(m.cle.clone());
        }
        fn etat(&self, _: &EtatService) {}
        fn alertes(&self, _: &[Message]) {}
        fn relu(&self, _: Option<&[Option<i32>]>) {}
        fn progression(&self, _: Option<u8>) {}
        fn envoye(&self, e: &Envoi) {
            self.envois.lock().unwrap().push(e.clone());
        }
    }

    /// Matériel simulé remplaçable : un adaptateur débranché, puis un autre.
    struct Materiel(Mutex<FabriqueSimulee>, Arc<HorlogeVirtuelle>);

    impl Fabrique for Materiel {
        fn lister(&self) -> Result<Vec<InfoPort>, String> {
            self.0.lock().unwrap().lister()
        }
        fn ouvrir(&self, nom: &str, format: Format, cible: Liaison) -> Result<Box<dyn Port>, String> {
            self.0.lock().unwrap().ouvrir(nom, format, cible)
        }
        fn changer_panneau(&self, panneau: &Panneau) {
            self.0.lock().unwrap().changer_panneau(panneau);
        }
    }

    /// Requêtes reçues, auxquelles le test répond quand il veut.
    #[derive(Clone, Default)]
    struct Fausse(Arc<Mutex<Vec<(Demande, Rendre)>>>);

    impl Source for Fausse {
        fn demander(&self, _: u32, demande: &Demande, rendre: Rendre) {
            self.0.lock().unwrap().push((demande.clone(), rendre));
        }
    }

    /// Le moteur sans son fil : le test fait les pas.
    struct Banc {
        moteur: Moteur,
        rx: Receiver<Ordre>,
        heure: Arc<AtomicI64>,
        service: Arc<Service>,
        materiel: Arc<Materiel>,
        temoin: Arc<Temoin>,
        source: Fausse,
        /// Requêtes servies : (départs, arrivées).
        servies: (usize, usize),
        publies: Arc<Mutex<Vec<EtatGare>>>,
        departs: Reponse,
        arrivees: Reponse,
    }

    fn enregistree(texte: &str) -> Reponse {
        Ok(Recue { corps: texte.into(), date: None })
    }

    fn panne() -> Reponse {
        Err(msg!("gare.erreur.http", code = 503))
    }

    impl Banc {
        fn new(heure: i64) -> Banc {
            let horloge = Arc::new(HorlogeVirtuelle::new());
            let materiel = Arc::new(Materiel(Mutex::new(FabriqueSimulee::new(horloge.clone())), horloge.clone()));
            let temoin = Arc::new(Temoin::default());
            let service = Arc::new(Service::demarrer(ConfigService {
                fabrique: materiel.clone(),
                horloge,
                sortie: temoin.clone(),
                heure: Arc::new(DateHeure::default),
                chemin_protocole: std::env::temp_dir().join("Palinc.log"),
            }));
            let (tx, rx) = mpsc::channel();
            let heure = Arc::new(AtomicI64::new(heure));
            let (h, source, publies) = (Arc::clone(&heure), Fausse::default(), Arc::new(Mutex::new(Vec::new())));
            let p = Arc::clone(&publies);
            let cfg = Config {
                service: Arc::clone(&service),
                source: Box::new(source.clone()),
                maintenant: Box::new(move || h.load(Ordering::Relaxed)),
                sortie: temoin.clone(),
                publier: Box::new(move |e| p.lock().unwrap().push(e.clone())),
            };
            Banc {
                moteur: Moteur::new(cfg, tx, Arc::default()),
                rx,
                heure,
                service,
                materiel,
                temoin,
                source,
                servies: (0, 0),
                publies,
                departs: enregistree(enregistre!("sierre_ir95_2228")),
                arrivees: enregistree(SANS_ARRIVEE),
            }
        }

        fn connecter(&self) {
            let p = ParametresConnexion {
                port: PORT_SIMULE.into(),
                bauds: 9600,
                format: "7E1".into(),
                cible: Liaison::Tableau,
                rts_emission: false,
            };
            self.service.executer(Operation::Connecter(p)).unwrap();
        }

        fn manuel(&self, op: Operation) {
            self.service.executer(op).unwrap();
        }

        fn demarrer(&mut self, voie: &str, bini: bool) -> Result<EtatGare, Message> {
            self.ordonner(|retour| Ordre::Demarrer { voie: voie.into(), bini, retour })
        }

        fn ordonner(&mut self, ordre: impl FnOnce(Retour) -> Ordre) -> Result<EtatGare, Message> {
            let (tx, rx) = mpsc::channel();
            self.moteur.traiter(ordre(tx));
            rx.try_recv().expect("une réponse à chaque ordre")
        }

        /// Répond aux requêtes en attente et fait les pas qui suivent.
        fn servir(&mut self) {
            loop {
                self.moteur.pas();
                let attente = std::mem::take(&mut *self.source.0.lock().unwrap());
                for (demande, rendre) in attente {
                    let reponse = match demande {
                        Demande::Departs { .. } => {
                            self.servies.0 += 1;
                            self.departs.clone()
                        }
                        Demande::Arrivees { .. } => {
                            self.servies.1 += 1;
                            self.arrivees.clone()
                        }
                        Demande::Parcours(_) => panne(),
                    };
                    rendre(reponse);
                }
                let mut recus = 0;
                while let Ok(o) = self.rx.try_recv() {
                    self.moteur.traiter(o);
                    recus += 1;
                }
                if recus == 0 {
                    return;
                }
            }
        }

        /// Avance de 10 en 10 secondes, en servant chaque requête.
        fn jusqu_a(&mut self, fin: i64) -> EtatGare {
            loop {
                self.servir();
                let t = self.heure.load(Ordering::Relaxed);
                if t >= fin {
                    return self.etat();
                }
                self.heure.store((t + 10).min(fin), Ordering::Relaxed);
            }
        }

        fn etat(&self) -> EtatGare {
            self.moteur.etat()
        }

        fn envois(&self) -> Vec<(GenreEnvoi, bool, Vec<i32>)> {
            let envois = std::mem::take(&mut *self.temoin.envois.lock().unwrap());
            envois.into_iter().map(|e| (e.genre, e.suivi, e.positions)).collect()
        }

        fn journal(&self) -> Vec<String> {
            let mut lignes = std::mem::take(&mut *self.temoin.journal.lock().unwrap());
            lignes.retain(|l| l.starts_with("gare.") || l.starts_with("affichage.bini"));
            lignes
        }

        fn terminus(&mut self) {
            self.departs = enregistree(enregistre!("departs_sierre_terminus_voie_3_modifie"));
            self.arrivees = enregistree(enregistre!("arrivees_sierre_terminus_voie_3_modifie"));
        }
    }

    fn cle(m: &Option<Message>) -> Option<&str> {
        m.as_ref().map(|m| m.cle.as_str())
    }

    fn train(p: &[i32]) -> (GenreEnvoi, bool, Vec<i32>) {
        (GenreEnvoi::Affichage, true, p.to_vec())
    }

    #[test]
    fn rien_avant_le_clic_ni_apres_l_arret() {
        let mut b = Banc::new(a(22, 23));
        b.connecter();
        b.jusqu_a(a(22, 25));
        assert_eq!((b.servies, b.etat()), ((0, 0), EtatGare::default()));
        b.demarrer("3", true).unwrap();
        b.jusqu_a(a(22, 25) + 10);
        assert_eq!(b.servies, (1, 1));
        let e = b.ordonner(|retour| Ordre::Arreter { retour: Some(retour) }).unwrap();
        assert_eq!((e.actif, e.phase, cle(&e.message)), (false, PhaseGare::Arret, Some("gare.arrete")));
        b.envois();
        b.jusqu_a(a(23, 30));
        assert_eq!((b.servies, b.envois()), ((1, 1), vec![]), "le tableau garde son affichage");
        // arrêter deux fois, ou régler sans suivi : sans effet
        assert_eq!(b.ordonner(|retour| Ordre::Arreter { retour: Some(retour) }).unwrap(), e);
        assert_eq!(b.ordonner(|retour| Ordre::Regler { bini: true, retour }).unwrap(), e);
    }

    /// Une soirée : chaque affichage part une fois, quand il change.
    #[test]
    fn envoie_seulement_ce_qui_change() {
        let mut b = Banc::new(a(22, 23));
        b.connecter();
        let e = b.demarrer(" 3 ", true).unwrap();
        assert_eq!((e.actif, e.phase, e.positions, e.voie), (true, PhaseGare::Chargement, None, Some("3".into())));
        let e = b.jusqu_a(a(22, 28) + 50);
        assert_eq!(b.envois(), [train(&IR95)]);
        assert_eq!(serde_json::to_value(&e).unwrap(), json!({
            "actif": true, "phase": "train", "voie": "3",
            "train": { "nom": "IR 95", "destination": "Genève", "heure": "22:28", "retard": null, "voie": "3",
                "voie_prevue": null, "supprime": false, "terminus": false },
            "positions": IR95, "envoye": true, "manques": [], "obsoletes": [],
            "derniere": a(22, 28) * 1000, "prochaine": a(22, 29) * 1000, "message": null, "horloge": null,
        }));
        b.jusqu_a(a(22, 52));
        let envois = b.envois();
        assert_eq!((envois.len(), &envois[0]), (2, &train(&IR90)));
        assert_eq!(b.servies.0, 30, "une requête par minute");
        assert_eq!(b.journal(), ["gare.actif", "gare.train", "gare.train", "gare.train"]);
    }

    #[test]
    fn refus_au_demarrage() {
        let refus = |b: &mut Banc, voie: &str| {
            let r = b.demarrer(voie, true).unwrap_err().cle;
            b.servir();
            assert!(b.servies == (0, 0) && !b.etat().actif);
            r
        };
        let mut b = Banc::new(a(22, 23));
        assert_eq!(refus(&mut b, "  "), "gare.erreur.sans_voie");
        let mut v = fictif::valbourg();
        v["id_api"] = json!(null);
        b.service.choisir_panneau(fictif::lire(&v)).unwrap();
        assert_eq!(refus(&mut b, "1"), "gare.erreur.sans_api");
        for m in v["modules"].as_array_mut().unwrap() {
            (m["palettes"], m["obsoletes"]) = (json!({}), json!([]));
        }
        v["bini"] = json!([]);
        b.service.choisir_panneau(fictif::lire(&v)).unwrap();
        assert_eq!(refus(&mut b, "1"), "gare.erreur.sans_textes");
        b.service.bloquer(msg!("panneau.introuvable", id = "x"));
        assert_eq!(refus(&mut b, "1"), "panneau.introuvable");
    }

    #[test]
    fn gare_absente_de_l_horaire() {
        let mut b = Banc::new(a(22, 23));
        b.departs = enregistree(enregistre!("erreur_id_inconnu_http200"));
        b.demarrer("3", true).unwrap();
        b.servir();
        assert_eq!((b.etat().actif, cle(&b.etat().message)), (false, Some("gare.erreur.sans_api")));
    }

    /// Commencé sans tableau : aperçu. La connexion ne l'arrête pas et envoie le
    /// train courant ; la déconnexion l'arrête.
    #[test]
    fn se_connecter_pendant_l_apercu() {
        let mut b = Banc::new(a(22, 23));
        b.demarrer("3", false).unwrap();
        b.servir();
        let e = b.etat();
        assert_eq!((e.positions.as_deref(), e.envoye), (Some(&IR95[..]), false));
        b.connecter();
        b.servir();
        assert_eq!((b.envois(), b.etat().envoye, b.etat().actif), (vec![train(&IR95)], true, true));
        b.manuel(Operation::Deconnecter);
        b.servir();
        assert_eq!((b.etat().actif, cle(&b.etat().message)), (false, Some("gare.arrete_manuel")));
    }

    /// Liaison perdue, pas déconnectée : le suivi continue en aperçu et renvoie
    /// tout au retour.
    #[test]
    fn liaison_perdue_puis_retrouvee() {
        let mut b = Banc::new(a(22, 23));
        b.connecter();
        b.demarrer("3", false).unwrap();
        b.servir();
        b.materiel.0.lock().unwrap().cotapi.debrancher();
        b.jusqu_a(a(22, 29));
        assert!(!b.service.etat().connecte && b.etat().actif && !b.etat().envoye);
        assert_eq!(b.envois().len(), 1);
        *b.materiel.0.lock().unwrap() = FabriqueSimulee::new(b.materiel.1.clone());
        b.connecter();
        b.servir();
        assert_eq!((b.envois(), b.etat().envoye), (vec![train(&IR90)], true));
    }

    #[test]
    fn toute_action_manuelle_l_emporte() {
        let actions: [fn() -> Operation; 4] = [
            || Operation::Effacer,
            || Operation::Bini,
            || Operation::Afficher { positions: IR90.to_vec(), verifier: false, delai: 5 },
            || Operation::Deconnecter,
        ];
        for action in actions {
            let mut b = Banc::new(a(22, 23));
            b.connecter();
            b.demarrer("3", true).unwrap();
            b.jusqu_a(a(22, 24) + 10);
            b.envois();
            b.manuel(action());
            let manuels = b.envois();
            assert!(manuels.iter().all(|e| !e.1));
            let e = b.jusqu_a(a(23, 30));
            assert_eq!((e.actif, cle(&e.message), e.positions), (false, Some("gare.arrete_manuel"), None));
            assert_eq!((b.envois(), b.servies.0), (vec![], 2), "ni envoi ni requête après {:?}", action());
        }
        // lire l'état ne touche à rien
        let mut b = Banc::new(a(22, 23));
        b.service.parametres(Parametres { envoi_seul: false, ..Parametres::default() });
        b.connecter();
        b.demarrer("3", false).unwrap();
        b.servir();
        b.manuel(Operation::LireEtat);
        b.servir();
        assert!(b.etat().actif);
    }

    /// Durée de l'affichage : le premier envoi du suivi l'annule ; elle repart à
    /// l'arrêt si un train est là, pas pour BINI.
    #[test]
    fn duree_de_l_affichage_pendant_le_suivi() {
        let minutes = |n: u64| std::time::Duration::from_secs(60 * n);
        let mut b = Banc::new(a(22, 23));
        b.service.parametres(Parametres { duree_min: 5, veille: Veille::Bleu, ..Parametres::default() });
        b.connecter();
        b.manuel(Operation::Afficher { positions: IR90.to_vec(), verifier: false, delai: 0 });
        let compte = |b: &Banc| {
            b.service.tic();
            matches!(b.service.etat().veille, Some(EtatVeille::Compte { .. }))
        };
        assert!(compte(&b));
        b.envois();

        // l'horaire n'a pas encore répondu : le compte continue
        b.demarrer("3", true).unwrap();
        assert!(compte(&b));
        b.jusqu_a(a(22, 23) + 10);
        assert_eq!(b.envois(), [train(&IR95)]);
        b.materiel.1.avancer(minutes(20));
        assert!(!compte(&b));

        b.ordonner(|retour| Ordre::Arreter { retour: Some(retour) }).unwrap();
        assert!(compte(&b));
        b.materiel.1.avancer(minutes(5));
        b.service.tic();
        assert_eq!(b.envois(), [(GenreEnvoi::Bleu, false, BLEU.to_vec())]);
        assert_eq!(b.service.etat().veille, Some(EtatVeille::EnVeille { montre: Veille::Bleu, raison: None }));

        // redémarré : le même train repart, la veille l'avait effacé
        b.demarrer("3", true).unwrap();
        b.jusqu_a(a(22, 23) + 20);
        assert_eq!(b.envois(), [train(&IR95)]);
        assert_eq!(b.service.etat().veille, None);

        // BINI automatique, puis arrêt : il reste
        let mut b = Banc::new(a(23, 0));
        b.service.parametres(Parametres { duree_min: 5, ..Parametres::default() });
        b.connecter();
        b.terminus();
        b.demarrer("3", true).unwrap();
        b.jusqu_a(a(23, 0) + 10);
        assert_eq!(b.envois(), [(GenreEnvoi::Bini, true, BINI.to_vec())]);
        b.ordonner(|retour| Ordre::Arreter { retour: Some(retour) }).unwrap();
        assert!(!compte(&b));
        b.materiel.1.avancer(minutes(60));
        b.service.tic();
        assert_eq!(b.envois(), vec![]);
    }

    /// L'horaire ne répond pas dès le départ : l'affichage fait à la main ne reste
    /// pas sans limite. La veille part à son heure, le suivi continue, et son
    /// premier train prend la place de la veille.
    #[test]
    fn horaire_muet_des_le_debut_avec_une_duree() {
        let minute = std::time::Duration::from_secs(60);
        for envoi_seul in [true, false] {
            let mut b = Banc::new(a(22, 20));
            b.service.parametres(Parametres { envoi_seul, duree_min: 2, veille: Veille::Bini, ..Parametres::default() });
            b.connecter();
            b.manuel(Operation::Afficher { positions: IR90.to_vec(), verifier: false, delai: 0 });
            b.envois();
            (b.departs, b.arrivees) = (panne(), panne());
            b.demarrer("3", true).unwrap();
            for passees in 1..=3 {
                b.materiel.1.avancer(minute);
                b.service.tic();
                b.jusqu_a(a(22, 20) + 60 * passees);
                let attendu = if passees == 2 { vec![(GenreEnvoi::Bini, false, BINI.to_vec())] } else { vec![] };
                assert_eq!(b.envois(), attendu, "minute {passees}");
                assert!(b.etat().actif);
            }
            assert_eq!(b.service.etat().veille, Some(EtatVeille::EnVeille { montre: Veille::Bini, raison: None }));
            (b.departs, b.arrivees) = (enregistree(enregistre!("sierre_ir95_2228")), enregistree(SANS_ARRIVEE));
            b.jusqu_a(a(22, 28));
            assert_eq!(b.envois(), [train(&IR95)]);
            assert_eq!(b.service.etat().veille, None);
        }
    }

    /// Une durée est choisie et le câble se débranche pendant le suivi : à la
    /// reconnexion, le train repart et il est entretenu, avec et sans relecture.
    #[test]
    fn reconnexion_pendant_le_suivi_avec_une_duree() {
        let minute = std::time::Duration::from_secs(60);
        for envoi_seul in [true, false] {
            let mut b = Banc::new(a(22, 23));
            b.service.parametres(Parametres { envoi_seul, duree_min: 5, ..Parametres::default() });
            b.connecter();
            b.demarrer("3", true).unwrap();
            b.jusqu_a(a(22, 23) + 10);
            assert_eq!(b.envois(), [train(&IR95)]);
            b.materiel.0.lock().unwrap().cotapi.debrancher();
            b.materiel.1.avancer(3 * minute);
            b.service.tic();
            assert!(!b.service.etat().connecte);
            b.servir();

            *b.materiel.0.lock().unwrap() = FabriqueSimulee::new(b.materiel.1.clone());
            b.connecter();
            b.servir();
            assert_eq!((b.envois(), b.etat().envoye), (vec![train(&IR95)], true));
            let recus = |b: &Banc| {
                let materiel = b.materiel.0.lock().unwrap();
                let c = materiel.cotapi.appareil();
                (c.recus.iter().filter(|t| t[5] == 0x02).count(), c.questions)
            };
            let avant = recus(&b);
            for _ in 0..30 {
                b.materiel.1.avancer(minute);
                b.service.tic();
            }
            let apres = recus(&b);
            let entretien = (apres.0 - avant.0, apres.1 - avant.1);
            assert_eq!(entretien, if envoi_seul { (10, 0) } else { (0, 30) }, "au-delà de la durée : le suivi décide");
            assert_eq!(b.service.etat().veille, None);
        }
    }

    /// La veille n'a pas pu partir, adaptateur débranché : l'affichage périmé ne
    /// revient pas à la reconnexion, même si le contrôleur le réclame.
    #[test]
    fn veille_manquee_puis_reconnexion() {
        let minute = std::time::Duration::from_secs(60);
        // la limite est retirée avant la reconnexion, ou après
        for avant in [false, true] {
            let b = Banc::new(a(22, 23));
            b.service.parametres(Parametres { envoi_seul: false, duree_min: 1, ..Parametres::default() });
            b.connecter();
            b.manuel(Operation::Afficher { positions: IR90.to_vec(), verifier: false, delai: 0 });
            b.materiel.0.lock().unwrap().cotapi.debrancher();
            b.materiel.1.avancer(minute);
            b.service.tic();
            assert!(!b.service.etat().connecte);
            *b.materiel.0.lock().unwrap() = FabriqueSimulee::new(b.materiel.1.clone());
            let sans_limite = || {
                b.service.parametres(Parametres { envoi_seul: false, ..Parametres::default() });
                b.service.tic();
            };
            if avant {
                sans_limite();
            }
            b.connecter();
            // contrôleur redémarré : S0 demande un renvoi
            b.materiel.0.lock().unwrap().cotapi.appareil().break_recu(std::time::Duration::from_millis(250));
            b.materiel.1.avancer(minute);
            b.service.tic();
            // même si l'on retire la limite, ce qui fait reprendre les questions
            if !avant {
                sans_limite();
            }
            let questions = b.materiel.0.lock().unwrap().cotapi.appareil().questions;
            b.materiel.1.avancer(minute);
            b.service.tic();
            assert_eq!(b.materiel.0.lock().unwrap().cotapi.appareil().questions, questions + 1);
            let recus = b.materiel.0.lock().unwrap().cotapi.appareil().recus.clone();
            assert!(recus.iter().all(|t| t[5] != 0x02), "{recus:?}");
            assert!(b.service.etat().connecte);
        }
    }

    /// Action pendant une requête : la réponse, arrivée après, n'envoie rien.
    #[test]
    fn action_manuelle_pendant_une_requete() {
        let mut b = Banc::new(a(22, 23));
        b.connecter();
        b.demarrer("3", false).unwrap();
        b.moteur.pas();
        assert_eq!(b.source.0.lock().unwrap().len(), 1);
        b.manuel(Operation::Effacer);
        b.servir();
        assert_eq!(b.envois(), [(GenreEnvoi::Bleu, false, BLEU.to_vec())]);
        assert!(!b.etat().actif && b.etat().train.is_none());
        // relancé dans la minute : cette réponse sert, sans nouvelle requête
        b.demarrer("3", false).unwrap();
        assert_eq!((b.etat().phase, b.servies.0), (PhaseGare::Train, 1));
        // arrêté puis relancé pendant la requête, avec une autre gare : ignorée
        let mut b = Banc::new(a(22, 23));
        b.demarrer("3", false).unwrap();
        b.service.choisir_panneau(fictif::lire(&fictif::valbourg())).unwrap();
        b.moteur.pas();
        b.demarrer("3", false).unwrap();
        let ancienne = b.source.0.lock().unwrap().remove(0);
        ancienne.1(b.departs.clone());
        while let Ok(o) = b.rx.try_recv() {
            b.moteur.traiter(o);
        }
        b.moteur.pas();
        assert_eq!((b.etat().actif, b.etat().phase), (true, PhaseGare::Chargement));
    }

    /// L'installation d'une mise à jour arrête le suivi, même en aperçu.
    #[test]
    fn mise_a_jour_de_l_application() {
        let mut b = Banc::new(a(22, 23));
        b.demarrer("3", false).unwrap();
        b.servir();
        b.service.reserver_arret().unwrap();
        b.jusqu_a(a(22, 40));
        assert_eq!((b.etat().actif, b.servies.0), (false, 1));
    }

    #[test]
    fn panne_puis_reprise() {
        let mut b = Banc::new(a(22, 23));
        b.connecter();
        b.demarrer("3", false).unwrap();
        b.servir();
        b.departs = panne();
        let e = b.jusqu_a(a(22, 28) + 50);
        assert_eq!((e.phase, cle(&e.message), e.envoye), (PhaseGare::HorsLigne, Some("gare.hors_ligne"), true));
        assert_eq!((b.envois(), e.derniere), (vec![train(&IR95)], Some(a(22, 23) * 1000)));
        let e = b.jusqu_a(a(22, 35));
        assert_eq!((cle(&e.message), e.train), (Some("gare.hors_ligne_bleu"), None));
        assert_eq!(b.envois(), [(GenreEnvoi::Bleu, true, BLEU.to_vec())]);
        assert_eq!(b.servies.0, 5, "22:23, 24, 25, 27, 31");
        b.departs = enregistree(enregistre!("sierre_ir95_2228"));
        let e = b.jusqu_a(a(22, 36));
        assert_eq!((e.phase, e.message, b.envois()), (PhaseGare::Train, None, vec![train(&IR90)]));
        assert_eq!(b.journal(), ["gare.actif", "gare.train", "gare.erreur.http", "gare.reprise", "gare.train"]);
    }

    /// Muette dès le départ : le tableau garde ce qu'il montrait.
    #[test]
    fn api_muette() {
        let mut b = Banc::new(a(22, 23));
        b.connecter();
        b.departs = panne();
        b.demarrer("3", true).unwrap();
        let e = b.jusqu_a(a(22, 50));
        assert_eq!((e.phase, cle(&e.message), e.positions), (PhaseGare::HorsLigne, Some("gare.erreur.http"), None));
        assert_eq!((b.envois(), b.servies), (vec![], (8, 0)), "22:23, 24, 26, 30, 35, 40, 45 et 50");
    }

    #[test]
    fn terminus_bini_puis_train_suivant() {
        let mut b = Banc::new(a(22, 40));
        b.terminus();
        b.connecter();
        b.demarrer("3", true).unwrap();
        let e = b.jusqu_a(a(23, 57) + 50);
        assert_eq!((e.phase, e.positions.as_deref(), e.envoye), (PhaseGare::Terminus, Some(&BINI[..]), true));
        assert!(e.train.unwrap().terminus && e.manques.is_empty());
        assert_eq!(b.envois(), [train(&IR90), (GenreEnvoi::Bini, true, BINI.to_vec())]);
        let e = b.jusqu_a(a(23, 58));
        assert_eq!(e.train.unwrap().heure, "00:08", "10 minutes avant son départ");
        assert_eq!(b.envois().len(), 1);
        assert_eq!(b.journal(), ["gare.actif", "gare.train", "gare.terminus", "gare.train"]);
        // case jamais cochée : ni arrivées ni BINI
        let mut b = Banc::new(a(22, 40));
        b.terminus();
        b.demarrer("3", false).unwrap();
        let e = b.jusqu_a(a(22, 55));
        assert_eq!((e.phase, e.train.unwrap().heure.as_str(), b.servies.1), (PhaseGare::Train, "00:08", 0));
    }

    #[test]
    fn case_decochee_pendant_le_suivi() {
        let mut b = Banc::new(a(22, 53));
        b.terminus();
        b.connecter();
        b.demarrer("3", true).unwrap();
        assert_eq!(b.jusqu_a(a(22, 54)).phase, PhaseGare::Terminus);
        b.envois();
        let e = b.ordonner(|retour| Ordre::Regler { bini: false, retour }).unwrap();
        assert_eq!((e.phase, e.train.unwrap().heure.as_str(), e.message), (PhaseGare::Train, "00:08", None));
        assert_eq!(b.envois().len(), 1);
        let e = b.ordonner(|retour| Ordre::Regler { bini: true, retour }).unwrap();
        assert_eq!((e.phase, e.envoye), (PhaseGare::Terminus, true));
    }

    /// Tableau sans palette BINI : pas d'arrivées, le train suivant. La gare et
    /// ses textes sont inventés, les trains sont ceux de Sierre.
    #[test]
    fn terminus_sur_un_tableau_sans_bini() {
        let mut b = Banc::new(a(22, 53));
        b.terminus();
        let texte = String::from_utf8(b.departs.clone().unwrap().corps).unwrap();
        b.departs = enregistree(&texte.replacen("8501509", "8599999", 1));
        b.service.choisir_panneau(fictif::lire(&fictif::hautepierre())).unwrap();
        b.connecter();
        b.demarrer("3", true).unwrap();
        let e = b.jusqu_a(a(22, 54));
        assert_eq!((e.phase, e.train.unwrap().heure.as_str(), b.servies), (PhaseGare::Train, "00:08", (2, 0)));
        // ordre des modules supposé : rien ne part avant l'accord de l'utilisateur
        assert_eq!((b.envois(), e.envoye, cle(&e.message)), (vec![], false, Some("panneau.ordre_a_confirmer")));
        b.service.confirmer_ordre();
        b.servir();
        assert_eq!((b.envois().len(), b.etat().envoye, b.etat().message), (1, true, None));
        assert_eq!(b.journal(), ["gare.actif", "affichage.bini_absent", "gare.train", "gare.sans_palette", "gare.sans_palette", "gare.sans_palette"]);
    }

    /// Palette de BINI rendue obsolète à la main, au terminus : comme un tableau
    /// sans BINI, avec la raison, et sans boucle d'essais.
    #[test]
    fn bini_rendu_obsolete_au_terminus() {
        let mut b = Banc::new(a(22, 53));
        b.terminus();
        b.connecter();
        b.demarrer("3", true).unwrap();
        assert_eq!(b.jusqu_a(a(22, 54)).phase, PhaseGare::Terminus);
        b.envois();
        b.journal();
        b.service.definir_obsolete("via2", 3, Some(true)).unwrap();
        let e = b.jusqu_a(a(23, 5));
        assert_eq!((e.actif, e.phase, cle(&e.message)), (true, PhaseGare::Train, Some("affichage.bini_obsolete")));
        assert_eq!((e.train.unwrap().heure.as_str(), e.envoye), ("00:08", true));
        assert_eq!(b.envois().len(), 1, "le train suivant, une fois");
        assert_eq!(b.journal(), ["affichage.bini_obsolete", "gare.train"]);
        // rétablie : BINI revient
        b.service.definir_obsolete("via2", 3, None).unwrap();
        let e = b.jusqu_a(a(23, 5));
        assert_eq!((e.phase, e.message, b.envois()), (PhaseGare::Terminus, None, vec![(GenreEnvoi::Bini, true, BINI.to_vec())]));
        // obsolète, et aucun train pour écraser le terminus : bleu, avec la raison
        b.service.definir_obsolete("via2", 3, Some(true)).unwrap();
        b.departs = enregistree(enregistre!("sierre_voie_3_sans_train_modifie"));
        let e = b.jusqu_a(a(23, 6));
        assert_eq!((e.phase, cle(&e.message)), (PhaseGare::AucunTrain, Some("affichage.bini_obsolete")));
    }

    /// L'état d'une palette change pendant le suivi : le train affiché est
    /// recomposé, sans nouvelle requête et sans arrêter le suivi.
    #[test]
    fn palette_rendue_obsolete_pendant_le_suivi() {
        let mut v = fictif::hautepierre();
        for (p, t) in [(20, "Genève"), (21, "Genève")] {
            v["modules"][5]["palettes"][p.to_string()] = json!({ "texte": t, "fond": "#2d327d", "couleur_texte": "#ffffff", "italique": false, "oeil": false });
        }
        v["ordre_prouve"] = json!(true);
        let mut b = Banc::new(a(22, 23));
        b.departs = enregistree(&enregistre!("sierre_ir95_2228").replacen("8501509", "8599999", 1));
        b.service.choisir_panneau(fictif::lire(&v)).unwrap();
        b.connecter();
        b.demarrer("3", false).unwrap();
        b.servir();
        let destination = |b: &Banc| (b.etat().positions.unwrap()[5], b.etat().obsoletes.len(), b.etat().envoye);
        assert_eq!(destination(&b), (20, 0, true));
        b.service.definir_obsolete("destination", 20, Some(true)).unwrap();
        b.servir();
        assert_eq!(destination(&b), (21, 0, true), "l'autre palette au même texte est valable");
        b.service.definir_obsolete("destination", 21, Some(true)).unwrap();
        b.servir();
        assert_eq!(destination(&b), (20, 1, true), "toutes obsolètes : le vrai texte quand même, et signalé");
        b.service.retablir_obsoletes().unwrap();
        b.servir();
        assert_eq!((destination(&b), b.servies.0, b.etat().actif), ((20, 0, true), 1, true));
        assert_eq!(b.envois().iter().map(|e| e.2[5]).collect::<Vec<_>>(), [20, 21, 20], "le même affichage ne repart pas");
    }

    /// Un envoi refusé se réessaie toutes les 10 secondes, pas à chaque pas.
    #[test]
    fn envoi_refuse() {
        let mut b = Banc::new(a(22, 23));
        b.connecter();
        b.demarrer("3", false).unwrap();
        b.service.bloquer(msg!("panneau.introuvable", id = "x"));
        for _ in 0..5 {
            b.servir();
        }
        assert_eq!((b.etat().envoye, cle(&b.etat().message)), (false, Some("panneau.introuvable")));
        let refus = |b: &Banc| b.temoin.journal.lock().unwrap().iter().filter(|c| *c == "panneau.introuvable").count();
        assert_eq!(refus(&b), 1);
        b.jusqu_a(a(22, 23) + 30);
        assert_eq!(refus(&b), 4);
    }

    /// Adresse du tableau corrigée pendant le suivi : le train repart, une fois.
    #[test]
    fn adresse_corrigee() {
        let mut b = Banc::new(a(22, 23));
        b.service.parametres(Parametres { adresse: 21, ..Parametres::default() });
        b.connecter();
        b.demarrer("3", false).unwrap();
        b.servir();
        assert_eq!(b.envois(), [train(&IR95)], "personne à cette adresse, mais rien ne le dit");
        b.service.parametres(Parametres { adresse: 20, ..Parametres::default() });
        b.jusqu_a(a(22, 25));
        assert_eq!((b.envois(), b.etat().envoye), (vec![train(&IR95)], true));
    }

    /// Une requête dont la réponse ne vient jamais est un échec comme un autre.
    #[test]
    fn reponse_jamais_rendue() {
        let mut b = Banc::new(a(22, 23));
        b.connecter();
        b.demarrer("3", false).unwrap();
        b.moteur.pas();
        let perdue = b.source.0.lock().unwrap().remove(0);
        b.jusqu_a(a(22, 23) + 30);
        assert_eq!((b.etat().phase, b.servies.0), (PhaseGare::Chargement, 0));
        b.jusqu_a(a(22, 23) + 40);
        assert_eq!((b.etat().phase, cle(&b.etat().message)), (PhaseGare::HorsLigne, Some("gare.erreur.sans_reponse")));
        b.jusqu_a(a(22, 25));
        assert_eq!((b.etat().phase, b.envois(), b.servies.0), (PhaseGare::Train, vec![train(&IR95)], 1));
        // elle arrive quand même, bien trop tard : ignorée
        perdue.1(panne());
        b.servir();
        assert_eq!(b.etat().phase, PhaseGare::Train);
    }

    /// Tableau remplacé pendant `gare_demarrer`, jeton lu juste avant : rien ne
    /// part au nouveau tableau d'après la gare de l'ancien.
    #[test]
    fn tableau_remplace_pendant_le_demarrage() {
        let mut b = Banc::new(a(22, 23));
        b.demarrer("3", false).unwrap();
        b.service.choisir_panneau(fictif::lire(&fictif::valbourg())).unwrap();
        b.moteur.session.as_mut().unwrap().jeton = b.service.jeton();
        b.connecter();
        b.servir();
        assert_eq!((b.etat().actif, b.envois()), (false, vec![]));
    }

    /// Horloge du PC fausse : un avertissement, une ligne au journal, et le suivi
    /// continue. Remise à l'heure, l'avertissement disparaît à la réponse suivante.
    #[test]
    fn horloge_fausse() {
        for (ecart, minutes) in [(0, None), (60, None), (-60, None), (61, Some("1")), (-61, Some("1")), (13 * 60 - 10, Some("13")), (-3600, Some("60"))] {
            let mut b = Banc::new(a(22, 23));
            let dater = |b: &mut Banc, avance: i64| {
                b.departs.as_mut().unwrap().date = Some(b.heure.load(Ordering::Relaxed) - avance);
            };
            b.connecter();
            b.demarrer("3", false).unwrap();
            assert_eq!(b.etat().horloge, None, "rien avant la première réponse");
            dater(&mut b, ecart);
            b.servir();
            let e = b.etat();
            assert_eq!(e.horloge, minutes.map(|m: &str| msg!("gare.horloge", minutes = m.parse::<i64>().unwrap())), "{ecart} s");
            assert_eq!((e.actif, e.envoye, e.message, b.envois()), (true, true, None, vec![train(&IR95)]));
            // une panne ne dit rien de l'horloge : l'avertissement reste, une ligne en tout
            b.departs = panne();
            b.jusqu_a(a(22, 26));
            assert_eq!((b.etat().phase, b.etat().horloge.is_some()), (PhaseGare::HorsLigne, minutes.is_some()));
            assert_eq!(b.journal().iter().filter(|l| *l == "gare.horloge").count(), usize::from(minutes.is_some()));
            // remise à l'heure : requête au plus tard deux minutes après, comme prévu
            b.heure.fetch_sub(ecart, Ordering::Relaxed);
            b.departs = enregistree(enregistre!("sierre_ir95_2228"));
            for _ in 0..13 {
                b.heure.fetch_add(10, Ordering::Relaxed);
                dater(&mut b, 0);
                b.servir();
            }
            assert_eq!((b.etat().horloge, b.etat().actif), (None, true));
        }
    }

    /// Voie changée sans arrêter : nouvel affichage, sans requête de plus.
    #[test]
    fn autre_voie_pendant_le_suivi() {
        let mut b = Banc::new(a(22, 23));
        b.connecter();
        b.demarrer("3", false).unwrap();
        b.servir();
        b.demarrer("2", false).unwrap();
        b.servir();
        let e = b.etat();
        assert_eq!((e.voie.as_deref(), e.train.unwrap().heure.as_str(), b.servies.0), (Some("2"), "22:31", 1));
        assert_eq!(b.envois().len(), 2);
        // une voie vide est refusée sans toucher au suivi
        assert!(b.demarrer("", false).is_err() && b.etat().actif);
    }

    /// Rien n'est publié quand rien ne change.
    #[test]
    fn evenements() {
        let mut b = Banc::new(a(22, 23));
        b.demarrer("3", false).unwrap();
        b.jusqu_a(a(22, 25) + 50);
        let publies = b.publies.lock().unwrap();
        assert_eq!(publies.iter().map(|e| e.phase).collect::<Vec<_>>()[..2], [PhaseGare::Chargement, PhaseGare::Train]);
        assert!(publies.len() <= 8, "{} événements en trois minutes", publies.len());
        assert!(publies.windows(2).all(|p| p[0] != p[1]));
    }

    /// Chaque scénario de capture, pas à pas : réponses enregistrées, heure fixe.
    #[test]
    fn captures() {
        let cas = |scenario: &str, voie: &str, secondes: u64| {
            let e = Enregistrement::pour(scenario);
            let b = Banc::new(e.a(0));
            let (tx, rx) = mpsc::channel();
            let mut m = Moteur::new(Config { source: Box::new(e.clone()), ..b.moteur.cfg }, tx, Arc::default());
            let (retour, recu) = mpsc::channel();
            m.traiter(Ordre::Demarrer { voie: voie.into(), bini: true, retour });
            recu.recv().unwrap().unwrap();
            for s in 0..=secondes {
                b.heure.store(e.a(s), Ordering::Relaxed);
                m.pas();
                while let Ok(o) = rx.try_recv() {
                    m.traiter(o);
                    m.pas();
                }
            }
            let e = m.etat();
            assert_eq!(e.horloge, scenario.contains("horloge").then(|| msg!("gare.horloge", minutes = 13)));
            let t = e.train.as_ref();
            (e.phase, t.map(|t| t.nom.clone()), t.and_then(|t| t.retard), t.is_some_and(|t| t.supprime), e.message.map(|m| m.cle))
        };
        let ir95 = || Some("IR 95".to_owned());
        assert_eq!(cas("comme-en-gare", "3", 3), (PhaseGare::Train, ir95(), None, false, None));
        assert_eq!(cas("gare-horloge", "3", 3), (PhaseGare::Train, ir95(), None, false, None));
        assert_eq!(cas("gare-a-l-heure", "3", 3), (PhaseGare::Train, ir95(), Some(0), false, None));
        assert_eq!(cas("gare-retard", "3", 3), (PhaseGare::Train, ir95(), Some(25), false, None));
        assert_eq!(cas("gare-supprime", "3", 3), (PhaseGare::Train, ir95(), None, true, None));
        assert_eq!(cas("gare-change-de-voie", "2", 3), (PhaseGare::Train, ir95(), None, false, None));
        assert_eq!(cas("gare-terminus", "3", 3), (PhaseGare::Terminus, Some("R 91".into()), None, false, None));
        assert_eq!(cas("gare-aucun-train", "3", 3).4.as_deref(), Some("gare.aucun_train_avant"));
        assert_eq!(cas("gare-hors-ligne", "3", 60), (PhaseGare::HorsLigne, ir95(), None, false, Some("gare.hors_ligne".into())));
    }

    #[test]
    fn fil_et_commandes() {
        let e = Enregistrement::pour("");
        let b = Banc::new(e.a(0));
        let gare = Gare::lancer(Config { source: Box::new(e), ..b.moteur.cfg });
        let demarrer = |voie: &str| gare.ordonner(|retour| Ordre::Demarrer { voie: voie.into(), bini: false, retour });
        assert_eq!(demarrer("").unwrap_err().cle, "gare.erreur.sans_voie");
        assert!(demarrer("3").unwrap().actif);
        let limite = Instant::now() + Duration::from_secs(10);
        while gare.etat.lock().unwrap().phase != PhaseGare::Train {
            assert!(Instant::now() < limite);
            std::thread::sleep(Duration::from_millis(10));
        }
        b.service.executer(Operation::Effacer).unwrap_err(); // pas connecté, mais une action manuelle
        while gare.etat.lock().unwrap().actif {
            assert!(Instant::now() < limite);
            std::thread::sleep(Duration::from_millis(10));
        }
        demarrer("3").unwrap();
        gare.fermer();
        assert!(!gare.ordonner(|retour| Ordre::Arreter { retour: Some(retour) }).unwrap().actif);
    }

    /// Le nom envoyé est celui que dit `confidentialite.intro`.
    #[test]
    fn nom_envoye() {
        let client = format!("{:?}", Horaire::default().client().unwrap());
        assert!(client.contains(&format!(r#""user-agent": "{PROGRAMME}""#)), "{client}");
    }

    /// Adresse exacte de la première requête, sans réseau.
    #[test]
    fn adresse_de_la_requete() {
        let url = adresse(8_501_509, &Demande::Departs { depuis: a(22, 28), limite: 200 });
        assert!(url.as_str().starts_with(
            "https://transport.opendata.ch/v1/stationboard?id=8501509&limit=200&transportations%5B%5D=train&showCancelled=1&datetime=2026-12-28+22%3A28&fields%5B%5D=station%2Fid&"
        ), "{url}");
        let p = Demande::Parcours(flapflap_core::horaire::Parcours { id: ".ojp-91-13.1&x".into(), date: "2026-12-28".into() });
        assert_eq!(adresse(1, &p).as_str(), "https://transport.opendata.ch/v1/trip?id=.ojp-91-13.1%26x&date=2026-12-28");
    }

    /// Le vrai réseau, à la main, 20 requêtes au plus, 2 s au moins entre deux :
    /// `cargo test -p flapflap-app essai_reel -- --ignored --nocapture`.
    #[test]
    #[ignore = "envoie des requêtes à transport.opendata.ch"]
    fn essai_reel() {
        /// Le réseau, avec une copie de chaque réponse pour le bilan.
        #[derive(Clone, Default)]
        struct Espion(Arc<Horaire>, Arc<Mutex<Vec<(Demande, Duration, Reponse)>>>);
        impl Source for Espion {
            fn demander(&self, id_api: u32, demande: &Demande, rendre: Rendre) {
                let (d, vues, debut) = (demande.clone(), Arc::clone(&self.1), Instant::now());
                let noter = move |r: Reponse| {
                    vues.lock().unwrap().push((d, debut.elapsed(), r.clone()));
                    rendre(r);
                };
                self.0.demander(id_api, demande, Box::new(noter));
            }
        }
        let espion = Espion::default();
        let bilan = |titre: &str| {
            for (demande, duree, r) in espion.1.lock().unwrap().drain(..) {
                let Recue { corps, date } = r.unwrap_or_else(|e| panic!("{titre} : {e}"));
                assert!(date.is_some_and(|d| (maintenant() - d).abs() < 90), "{titre} : {date:?}");
                let v: serde_json::Value = serde_json::from_slice(&corps).unwrap();
                let trains = v["stationboard"].as_array().cloned().unwrap_or_default();
                let n = |f: &dyn Fn(&serde_json::Value) -> bool| trains.iter().filter(|t| f(t)).count();
                println!(
                    "{titre} {} : {} octets en {} ms, {} trains, {} avec temps réel, {} en retard, {} voies réelles, {} sans voie, {} supprimés",
                    if matches!(demande, Demande::Arrivees { .. }) { "arrivées" } else { demande.chemin() },
                    corps.len(),
                    duree.as_millis(),
                    trains.len(),
                    n(&|t| !t["stop"]["delay"].is_null()),
                    n(&|t| t["stop"]["delay"].as_i64() > Some(0)),
                    n(&|t| !t["stop"]["prognosis"]["platform"].is_null()),
                    n(&|t| t["stop"]["platform"].is_null()),
                    n(&|t| t["cancelled"] == true),
                );
            }
        };

        // le moteur entier et le tableau simulé de Sierre, une minute
        let b = Banc::new(0);
        b.connecter();
        let publies = Arc::clone(&b.publies);
        let gare = Gare::lancer(Config { source: Box::new(espion.clone()), maintenant: Box::new(maintenant), ..b.moteur.cfg });
        gare.ordonner(|retour| Ordre::Demarrer { voie: "3".into(), bini: true, retour }).unwrap();
        std::thread::sleep(Duration::from_secs(64));
        gare.ordonner(|retour| Ordre::Arreter { retour: Some(retour) }).unwrap();
        bilan("Sierre");
        for e in publies.lock().unwrap().iter() {
            println!("  {}", serde_json::to_string(e).unwrap());
        }
        let envois = std::mem::take(&mut *b.temoin.envois.lock().unwrap());
        for e in &envois {
            println!("  envoyé : {:?} {}", e.genre, Panneau::sierre().textes(&e.positions));
        }
        assert!(!envois.is_empty() && envois.iter().all(|e| e.suivi));

        // d'autres gares : lecture seule
        for (nom, id, voie) in [("Genève-Aéroport", 8_501_026, "1"), ("Zürich HB", 8_503_000, "41"), ("Winterthur", 8_506_000, "3"), ("Bern", 8_507_000, "5")] {
            std::thread::sleep(Duration::from_secs(2));
            let mut suivi = Suivi::new(id, voie, true, maintenant());
            let fin = Instant::now() + Duration::from_secs(9);
            let (tx, rx) = mpsc::channel();
            while Instant::now() < fin {
                if let Some(d) = suivi.demande(maintenant()) {
                    let tx = tx.clone();
                    espion.demander(id, &d, Box::new(move |r| tx.send(r).unwrap()));
                    let r = rx.recv().unwrap();
                    assert_eq!(suivi.recevoir(maintenant(), r.as_ref().map(|r| r.corps.as_slice()).map_err(Message::clone)), Nouvelle::Rien, "{nom}");
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            bilan(nom);
            let vue = suivi.vue(maintenant());
            let train = vue.entree.as_ref().map(TrainGare::from);
            println!("  voie {voie} : {:?} {train:?} {:?}", vue.phase, vue.message.map(|m| m.to_string()));
            assert!(!matches!(vue.phase, PhaseGare::Chargement | PhaseGare::HorsLigne), "{nom}");
        }
    }
}
