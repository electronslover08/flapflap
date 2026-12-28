//! « Comme en gare » : lecture des réponses de l'horaire, file de la voie, choix
//! du train et composition des palettes. Ni réseau ni horloge ici : les réponses
//! et l'heure (secondes depuis 1970, UTC) sont des paramètres. Le réseau, le fil
//! et les envois sont dans `src-tauri/src/gare.rs`.
//!
//! Source : `transport.opendata.ch` (« Timetable data: opentransportdata.swiss »).
//! Pièges de l'API, tous observés :
//! - sans `datetime`, un train en retard disparaît dès que son heure prévue est
//!   passée, même s'il est encore à quai : `datetime` est toujours envoyé ;
//! - un train qui finit dans la gare n'est que dans les arrivées, et il en
//!   disparaît une fois arrivé : [`Suivi`] le garde en mémoire ;
//! - `to` peut être une gare déjà passée : voir [`Demande::Parcours`] ;
//! - `delay` nul veut dire « pas de temps réel », pas « à l'heure » ;
//! - `prognosis.arrival` contient l'heure de la requête : jamais lu.
//!
//! Ordre de la file : heure réelle, un départ avant un terminus de la même
//! minute, puis numéro du train. L'ordre de la réponse ne compte donc pas.

use crate::horloge::DateHeure;
use crate::message::{liste, Message, Param, VIRGULE};
use crate::msg;
use crate::panneau::{Fonction, ModulePanneau, Panneau, PaletteVisee};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

const MINUTE: i64 = 60;

// Règles du suivi (décisions du projet : BINI, 2 et 10 minutes).
/// BINI reste au moins ce temps après l'arrivée du train au terminus.
pub const BINI_APRES_ARRIVEE: i64 = 2 * MINUTE;
/// Le train suivant prend la place de BINI ce temps avant son départ.
pub const BINI_AVANT_DEPART: i64 = 10 * MINUTE;
/// L'horaire est à la minute : le train de 22:28 est parti à 22:29.
pub const DUREE_DEPART: i64 = MINUTE;

// Rythme des requêtes.
/// Entre deux requêtes de même nature, au moins.
pub const PERIODE: i64 = MINUTE;
/// Attente la plus longue après des erreurs répétées.
pub const ATTENTE_MAX: i64 = 5 * MINUTE;
/// Arrivées, quand aucun terminus n'est attendu bientôt.
pub const PERIODE_ARRIVEES: i64 = 10 * MINUTE;
/// Avant l'arrivée d'un terminus de la voie, les arrivées sont lues chaque minute.
const APPROCHE_TERMINUS: i64 = 5 * MINUTE;
/// Les arrivées tombent entre deux lectures des départs.
const DECALAGE_ARRIVEES: i64 = 30;
/// Entre deux requêtes de nature différente, au moins.
const ESPACEMENT: i64 = 2;
/// Une réponse qui tarde plus est perdue : le réseau abandonne avant (15 s).
const ATTENTE_REPONSE: i64 = 30;

// Fenêtre demandée.
/// Première requête, ou après une longue interruption : trains déjà en retard.
pub const RECUL_INITIAL: i64 = 120 * MINUTE;
/// Requêtes suivantes : un retard annoncé après l'heure prévue est encore vu.
pub const RECUL_MIN: i64 = 15 * MINUTE;
/// Trains lus après maintenant ; ceux du recul s'y ajoutent.
const LIMITE: i64 = 100;
/// Longueur la plus grande d'une réponse. Mesuré à Zürich HB, un lundi à midi :
/// 226 Ko en 0,4 s, 3 h 19 de départs.
const LIMITE_MAX: i64 = 300;
/// Trains lus après maintenant, même avec le plus long recul : sans eux, un train
/// très en retard cacherait le vrai prochain.
const LIMITE_APRES: i64 = 50;
/// Au-delà, un retard est une valeur abîmée. Un train écrasé reste ignoré ce
/// temps (l'API peut le redonner).
const RETARD_MAX: i64 = 24 * 60 * MINUTE;

// ------------------------------------------------------------ heure
/// Jours depuis le 1er janvier 1970 (calendrier grégorien).
fn jours(annee: i64, mois: i64, jour: i64) -> i64 {
    // année qui commence en mars : le 29 février est son dernier jour
    let a = if mois <= 2 { annee - 1 } else { annee };
    let ere = a.div_euclid(400);
    let an = a.rem_euclid(400);
    let j = (153 * ((mois + 9) % 12) + 2) / 5 + jour - 1;
    ere * 146_097 + an * 365 + an / 4 - an / 100 + j - 719_468
}

/// (année, mois, jour) d'un nombre de jours depuis 1970.
fn date(jours: i64) -> (i64, i64, i64) {
    let j = jours + 719_468;
    let ere = j.div_euclid(146_097);
    let je = j.rem_euclid(146_097);
    let an = (je - je / 1460 + je / 36_524 - je / 146_096) / 365;
    let ja = je - (365 * an + an / 4 - an / 100);
    let m = (5 * ja + 2) / 153;
    let mois = if m < 10 { m + 3 } else { m - 9 };
    (an + ere * 400 + i64::from(mois <= 2), mois, ja - (153 * m + 2) / 5 + 1)
}

/// Heure suisse d'un instant, sans dépendre du fuseau du PC : UTC + 1 h, + 2 h
/// du dernier dimanche de mars au dernier dimanche d'octobre (01:00 UTC).
pub fn heure_suisse(instant: i64) -> DateHeure {
    let (annee, _, _) = date(instant.div_euclid(86_400));
    let bascule = |mois: i64| {
        let dernier = jours(annee, mois, 31); // mars et octobre ont 31 jours
        let dimanche = (dernier + 4).rem_euclid(7); // 0 = dimanche (1.1.1970 : jeudi)
        (dernier - dimanche) * 86_400 + 3600
    };
    let ete = (bascule(3)..bascule(10)).contains(&instant);
    let local = instant + if ete { 7200 } else { 3600 };
    let (annee, mois, jour) = date(local.div_euclid(86_400));
    let s = local.rem_euclid(86_400);
    DateHeure {
        annee: annee as u16,
        mois: mois as u8,
        jour: jour as u8,
        heure: (s / 3600) as u8,
        minute: (s / 60 % 60) as u8,
        seconde: (s % 60) as u8,
    }
}

/// « 22:28 ».
fn heure_minute(instant: i64) -> String {
    let h = heure_suisse(instant);
    format!("{:02}:{:02}", h.heure, h.minute)
}

fn nombre(texte: Option<&str>) -> Option<i64> {
    texte.filter(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()))?.parse().ok()
}

/// « 2026-12-27T22:28:00+0100 » : l'API n'écrit pas le deux-points du décalage
/// (ce n'est pas du RFC 3339) ; il est accepté aussi, comme « Z ».
fn lire_instant(t: &str) -> Option<i64> {
    let n = |r: std::ops::Range<usize>| nombre(t.get(r));
    let separateurs = [(4, "-"), (7, "-"), (10, "T"), (13, ":"), (16, ":")];
    if !separateurs.iter().all(|&(i, s)| t.get(i..i + 1) == Some(s)) {
        return None;
    }
    let (mois, jour) = (n(5..7)?, n(8..10)?);
    if !(1..=12).contains(&mois) || !(1..=31).contains(&jour) {
        return None;
    }
    let decalage = match t.get(19..)? {
        "Z" => 0,
        d => {
            let signe = match d.get(..1)? {
                "+" => 1,
                "-" => -1,
                _ => return None,
            };
            let minutes = d.get(3..).map(|m| m.trim_start_matches(':')).filter(|m| m.len() == 2);
            signe * (nombre(d.get(1..3))? * 3600 + nombre(minutes)? * 60)
        }
    };
    Some(jours(n(0..4)?, mois, jour) * 86_400 + n(11..13)? * 3600 + n(14..16)? * 60 + n(17..19)? - decalage)
}

/// Heure du serveur, dans l'en-tête `Date` de ses réponses :
/// « Mon, 28 Dec 2026 21:28:00 GMT ».
pub fn lire_date(t: &str) -> Option<i64> {
    const MOIS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let [_, jour, mois, annee, heure, "GMT"] = t.split(' ').collect::<Vec<_>>()[..] else { return None };
    let mois = MOIS.iter().position(|m| *m == mois)? + 1;
    lire_instant(&format!("{annee}-{mois:02}-{jour}T{heure}Z"))
}

/// Heure et minute telles que l'horaire les écrit, sans conversion de fuseau.
fn lire_heure(t: &str) -> Option<(u8, u8)> {
    let (h, m) = (nombre(t.get(11..13))?, nombre(t.get(14..16))?);
    (t.get(10..11) == Some("T") && h < 24 && m < 60).then_some((h as u8, m as u8))
}

// ------------------------------------------------------------ voies
/// Numéros d'une voie : « 3 », « 3A-C » (secteurs) → 3 ; « 41/42 » → 41 et 42 ;
/// « 13AB » → 13. Forme inconnue : aucun.
fn numeros(voie: &str) -> Vec<u32> {
    let voie = voie.trim().trim_end_matches('!');
    let mut lus = Vec::new();
    for partie in voie.splitn(2, '/') {
        let fin = partie.bytes().take_while(u8::is_ascii_digit).count();
        let (n, reste) = partie.split_at(fin);
        let secteur = reste.is_empty() || reste.starts_with(|c: char| c.is_ascii_uppercase());
        match n.parse() {
            Ok(n) if secteur => lus.push(n),
            _ => return Vec::new(),
        }
    }
    lus
}

/// Même voie, secteurs mis à part. Une voie sans numéro se compare par son nom.
pub fn meme_voie(a: &str, b: &str) -> bool {
    let (na, nb) = (numeros(a), numeros(b));
    if na.is_empty() || nb.is_empty() {
        return !a.trim().is_empty() && a.trim() == b.trim();
    }
    na.iter().any(|n| nb.contains(n))
}

// ------------------------------------------------------------ réponses
/// Pourquoi une réponse ne sert à rien.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Panne {
    /// Pas de réponse, code d'erreur ou contenu illisible : à redemander.
    Passagere(Message),
    /// L'horaire ne connaît pas cette gare : redemander n'y changera rien.
    GareInconnue,
}

impl Panne {
    pub fn message(&self) -> Message {
        match self {
            Panne::Passagere(m) => m.clone(),
            Panne::GareInconnue => msg!("gare.erreur.sans_api"),
        }
    }
}

fn illisible(detail: impl Into<Param>) -> Panne {
    Panne::Passagere(msg!("gare.erreur.reponse", detail = detail))
}

#[derive(Deserialize)]
struct GareLue {
    id: Option<String>,
    name: Option<String>,
}

#[derive(Default, Deserialize)]
struct Pronostic {
    platform: Option<String>,
    departure: Option<String>,
}

#[derive(Deserialize)]
struct ArretLu {
    departure: Option<String>,
    delay: Option<i64>,
    platform: Option<String>,
    prognosis: Option<Pronostic>,
}

#[derive(Deserialize)]
struct EtapeLue {
    station: Option<GareLue>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
pub struct Parcours {
    pub id: String,
    pub date: String,
}

#[derive(Deserialize)]
struct TrainLu {
    stop: ArretLu,
    name: Option<String>,
    category: Option<String>,
    number: Option<String>,
    to: Option<String>,
    #[serde(rename = "passList")]
    etapes: Option<Vec<EtapeLue>>,
    cancelled: Option<bool>,
    trip: Option<Parcours>,
}

#[derive(Deserialize)]
struct TableauLu {
    station: Option<GareLue>,
    stationboard: Vec<TrainLu>,
}

/// Un départ, ou une arrivée (`type=arrival` a la même forme : l'heure
/// d'arrivée y est dans `stop.departure`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Train {
    /// Numéro du train (« 001738 »), pas de la ligne.
    pub numero: String,
    pub categorie: String,
    /// « 95 » ; None si la ligne n'a pas de numéro.
    pub ligne: Option<String>,
    /// Destination telle que l'API la donne.
    pub destination: String,
    /// Heure prévue à l'horaire.
    pub prevu: i64,
    pub heure: (u8, u8),
    /// Heure réelle annoncée, sinon l'heure prévue.
    pub reel: i64,
    /// Minutes ; None : pas de temps réel.
    pub retard: Option<i64>,
    /// Voie annoncée, et voie de l'horaire si elle est différente.
    pub voie: String,
    pub voie_prevue: Option<String>,
    pub supprime: bool,
    /// Arrêts après la gare interrogée, dans l'ordre du parcours.
    pub arrets: Vec<String>,
    pub parcours: Option<Parcours>,
}

impl Train {
    /// « IR 95 » ; sans numéro de ligne, celui du train : « EC 76 ».
    pub fn nom(&self) -> String {
        let numero = self.ligne.as_deref().unwrap_or(self.numero.trim_start_matches('0'));
        format!("{} {numero}", self.categorie).trim().to_owned()
    }

    fn cle(&self) -> Cle {
        (self.prevu, self.numero.clone())
    }

    /// `to` hors de la liste des arrêts : une gare plus loin, où le train change
    /// de numéro, ou une gare déjà passée. Seul le parcours entier le dit.
    fn destination_a_verifier(&self) -> Option<&Parcours> {
        let connue = self.arrets.contains(&self.destination);
        self.parcours.as_ref().filter(|_| !connue && !self.arrets.is_empty() && !self.destination.is_empty())
    }
}

/// Un train d'un jour : (heure prévue, numéro).
type Cle = (i64, String);

/// Réponse lue de `/stationboard`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tableau {
    /// Nom de la gare interrogée, tel que `to` l'écrit pour un terminus.
    pub gare: String,
    pub trains: Vec<Train>,
}

fn lire_train(t: TrainLu) -> Option<Train> {
    // sans heure, un train ne peut pas entrer dans une file (jamais observé)
    let depart = t.stop.departure?;
    let prevu = lire_instant(&depart)?;
    let heure = lire_heure(&depart)?;
    let prognostic = t.stop.prognosis.unwrap_or_default();
    let possible = -RETARD_MAX..=RETARD_MAX;
    let retard = t.stop.delay.filter(|r| (-RETARD_MAX / MINUTE..=RETARD_MAX / MINUTE).contains(r));
    let reel = prognostic.departure.as_deref().and_then(lire_instant).filter(|r| possible.contains(&(r - prevu)));
    let prevue = t.stop.platform.unwrap_or_default();
    let voie = prognostic.platform.filter(|p| !p.trim().is_empty()).unwrap_or_else(|| prevue.clone());
    let changee = !prevue.trim().is_empty() && !meme_voie(&voie, &prevue);
    let numero = t.name.unwrap_or_default();
    Some(Train {
        ligne: t.number.filter(|n| !n.trim().is_empty() && *n != numero),
        numero,
        categorie: t.category.unwrap_or_default(),
        destination: t.to.unwrap_or_default(),
        prevu,
        heure,
        reel: reel.unwrap_or(prevu + retard.unwrap_or(0) * MINUTE),
        retard,
        voie_prevue: changee.then_some(prevue),
        voie,
        supprime: t.cancelled.unwrap_or(false),
        arrets: t.etapes.unwrap_or_default().into_iter().skip(1).filter_map(|e| e.station?.name).collect(),
        parcours: t.trip,
    })
}

/// Lit une réponse de `/stationboard` et vérifie qu'elle parle de notre gare :
/// un `id` inconnu rend `station: null`, et un `id` pris pour un nom, une autre
/// gare, les deux avec le code 200.
pub fn analyser(corps: &[u8], id_api: u32) -> Result<Tableau, Panne> {
    let t: TableauLu = serde_json::from_slice(corps).map_err(|e| illisible(e.to_string()))?;
    let gare = t.station.ok_or(Panne::GareInconnue)?;
    if gare.id.as_deref().and_then(|i| i.parse().ok()) != Some(id_api) {
        return Err(Panne::GareInconnue);
    }
    Ok(Tableau { gare: gare.name.unwrap_or_default(), trains: t.stationboard.into_iter().filter_map(lire_train).collect() })
}

/// Lit une réponse de `/trip` : `to` est-elle avant la gare interrogée ? Faux si
/// elle est plus loin, ou si le parcours ne permet pas de le dire.
fn destination_depassee(corps: &[u8], id_api: u32, destination: &str) -> Result<bool, Panne> {
    #[derive(Deserialize)]
    struct TripLu {
        #[serde(rename = "passList")]
        etapes: Vec<EtapeLue>,
    }
    #[derive(Deserialize)]
    struct Reponse {
        trips: Vec<TripLu>,
    }
    let r: Reponse = serde_json::from_slice(corps).map_err(|e| illisible(e.to_string()))?;
    let Some(trajet) = r.trips.into_iter().next() else { return Ok(false) };
    let gares: Vec<GareLue> = trajet.etapes.into_iter().filter_map(|e| e.station).collect();
    let ici = gares.iter().position(|g| g.id.as_deref().and_then(|i| i.parse().ok()) == Some(id_api));
    let la_bas = gares.iter().rposition(|g| g.name.as_deref() == Some(destination));
    Ok(matches!((la_bas, ici), (Some(d), Some(i)) if d < i))
}

// ------------------------------------------------------------ requêtes
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Demande {
    /// Départs depuis cette heure prévue.
    Departs { depuis: i64, limite: u32 },
    Arrivees { depuis: i64, limite: u32 },
    /// Parcours entier d'un train : seulement si sa destination n'est pas dans
    /// ses arrêts, une fois par train.
    Parcours(Parcours),
}

/// Champs demandés : la réponse est huit fois plus courte.
const CHAMPS: [&str; 16] = [
    "station/id",
    "station/name",
    "stationboard/stop/departure",
    "stationboard/stop/delay",
    "stationboard/stop/platform",
    "stationboard/stop/prognosis/platform",
    "stationboard/stop/prognosis/departure",
    "stationboard/name",
    "stationboard/category",
    "stationboard/number",
    "stationboard/to",
    "stationboard/cancelled",
    "stationboard/passList/station/id",
    "stationboard/passList/station/name",
    "stationboard/trip/id",
    "stationboard/trip/date",
];

impl Demande {
    /// Dernière partie de l'adresse, après `/v1/`.
    pub fn chemin(&self) -> &'static str {
        match self {
            Demande::Departs { .. } | Demande::Arrivees { .. } => "stationboard",
            Demande::Parcours(_) => "trip",
        }
    }

    pub fn parametres(&self, id_api: u32) -> Vec<(&'static str, String)> {
        let (depuis, limite) = match self {
            Demande::Departs { depuis, limite } | Demande::Arrivees { depuis, limite } => (*depuis, *limite),
            Demande::Parcours(p) => return vec![("id", p.id.clone()), ("date", p.date.clone())],
        };
        let d = heure_suisse(depuis);
        let mut params = vec![
            ("id", id_api.to_string()),
            ("limit", limite.to_string()),
            ("transportations[]", "train".to_owned()),
            ("showCancelled", "1".to_owned()),
            ("datetime", format!("{:04}-{:02}-{:02} {:02}:{:02}", d.annee, d.mois, d.jour, d.heure, d.minute)),
        ];
        if matches!(self, Demande::Arrivees { .. }) {
            params.push(("type", "arrival".to_owned()));
        }
        params.extend(CHAMPS.map(|c| ("fields[]", c.to_owned())));
        params
    }
}

/// Attente après `erreurs` échecs de suite : 1, 2, 4 puis 5 minutes.
pub fn attente(erreurs: u32) -> i64 {
    (PERIODE << erreurs.saturating_sub(1).min(8)).min(ATTENTE_MAX)
}

// ------------------------------------------------------------ file de la voie
/// Une place de la file : un départ, ou un train qui finit ici.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entree {
    pub train: Train,
    pub terminus: bool,
}

/// Quand la place `i` d'une file triée est libérée (None : jamais). Un départ :
/// une fois sa minute passée. Un terminus : quand le train suivant l'écrase, à
/// la plus tardive de ces deux heures : arrivée + 2 min, départ suivant - 10 min.
fn liberation(file: &[Entree], i: usize) -> Option<i64> {
    let e = &file[i];
    if !e.terminus {
        return Some(e.train.reel + DUREE_DEPART);
    }
    let suivant = file.get(i + 1)?;
    Some((e.train.reel + BINI_APRES_ARRIVEE).max(suivant.train.reel - BINI_AVANT_DEPART))
}

/// Une nature de requête : ses dates et ses échecs.
#[derive(Clone, Debug, Default)]
struct Lecture {
    /// Envoi de la dernière requête.
    derniere: Option<i64>,
    /// Dernière réponse valable.
    reussie: Option<i64>,
    /// Échecs de suite.
    erreurs: u32,
    prochaine: i64,
    /// La prochaine requête reprend tout depuis deux heures.
    large: bool,
    /// Secondes entre deux trains, en moyenne, dans la dernière réponse.
    cadence: Option<i64>,
}

impl Lecture {
    fn new(maintenant: i64) -> Self {
        Lecture { prochaine: maintenant, large: true, ..Lecture::default() }
    }

    /// Une dernière requête dans le futur : l'horloge du PC a été reculée.
    fn due(&self, maintenant: i64) -> bool {
        maintenant >= self.prochaine || maintenant + PERIODE < self.derniere.unwrap_or(self.prochaine)
    }

    /// Début et longueur de la prochaine réponse. `attendu` : heure prévue du plus
    /// ancien train pas encore passé, sur **toutes** les voies, car un train en
    /// retard peut être amené sur la nôtre.
    fn fenetre(&self, maintenant: i64, attendu: Option<i64>) -> (i64, u32) {
        let large = self.large || self.reussie.is_none_or(|r| maintenant - r > RECUL_MIN);
        let voulu = attendu.map_or(0, |a| maintenant - a).max(if large { RECUL_INITIAL } else { RECUL_MIN });
        let recul = self.cadence.map_or(voulu, |c| voulu.min(c * (LIMITE_MAX - LIMITE_APRES)));
        let passes = self.cadence.map_or(0, |c| recul / c);
        let limite = if large { LIMITE_MAX } else { (LIMITE + passes).min(LIMITE_MAX) };
        (maintenant - recul, limite as u32)
    }

    fn envoyee(&mut self, maintenant: i64) {
        self.derniere = Some(maintenant);
        self.prochaine = maintenant + PERIODE;
    }

    fn recue(&mut self, maintenant: i64, trains: &[Train]) {
        self.reussie = Some(maintenant);
        self.erreurs = 0;
        self.large = false;
        let prevus = || trains.iter().map(|t| t.prevu);
        let duree = prevus().max().zip(prevus().min()).map(|(fin, debut)| fin - debut);
        self.cadence = duree.map(|d| d / trains.len() as i64).filter(|c| *c > 0);
    }

    fn echouee(&mut self, maintenant: i64) {
        self.erreurs += 1;
        self.prochaine = maintenant + attente(self.erreurs);
    }

    /// Reprise tout de suite, mais jamais avant une période.
    fn relancer(&mut self, maintenant: i64) {
        self.prochaine = self.derniere.map_or(maintenant, |d| d + PERIODE);
        self.large = true;
    }

    fn essayee(&self) -> bool {
        self.reussie.is_some() || self.erreurs > 0
    }
}

/// Internet ne répond plus.
#[derive(Clone, Debug)]
struct HorsLigne {
    raison: Message,
    /// Ce que le tableau montrait : gardé jusqu'au départ du train.
    garde: Option<Entree>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PhaseGare {
    #[default]
    Arret,
    Chargement,
    Train,
    Terminus,
    AucunTrain,
    HorsLigne,
}

/// Ce que le tableau doit montrer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cible {
    /// Rien de connu encore : ne pas toucher au tableau.
    Attendre,
    /// Le train de la vue.
    Train,
    Bini,
    Bleu,
}

/// Situation de la voie à un instant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vue {
    pub phase: PhaseGare,
    pub cible: Cible,
    pub entree: Option<Entree>,
    pub message: Option<Message>,
}

/// Ce qu'une réponse change, pour le journal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Nouvelle {
    Rien,
    /// Première panne : la raison.
    HorsLigne(Message),
    Reprise,
    /// L'horaire n'a pas cette gare : le suivi ne peut pas marcher.
    GareInconnue,
}

/// Suivi d'une voie : mémoire des réponses, file, et requête suivante.
#[derive(Clone, Debug)]
pub struct Suivi {
    id_api: u32,
    voie: String,
    /// BINI au terminus (coché, et possible sur ce tableau).
    bini: bool,
    /// Dernière réponse, toutes voies et trains partis compris.
    departs: Vec<Train>,
    /// Trains qui finissent ici, toutes voies : l'API les oublie à l'arrivée.
    terminus: Vec<Train>,
    /// Terminus déjà écrasés par un autre train : BINI ne revient pas.
    ecrases: BTreeSet<Cle>,
    /// Parcours lus : la destination annoncée est-elle déjà passée ?
    destinations: BTreeMap<Parcours, bool>,
    lecture_departs: Lecture,
    lecture_arrivees: Lecture,
    lecture_parcours: Lecture,
    /// Requête sans réponse pour l'instant, et son heure.
    en_cours: Option<(Demande, i64)>,
    /// Dernière requête, de toute nature.
    derniere: Option<i64>,
    hors_ligne: Option<HorsLigne>,
    /// Tout ce qu'il faut pour le premier affichage est arrivé.
    pret: bool,
}

impl Suivi {
    pub fn new(id_api: u32, voie: &str, bini: bool, maintenant: i64) -> Suivi {
        Suivi {
            id_api,
            voie: voie.to_owned(),
            bini,
            departs: Vec::new(),
            terminus: Vec::new(),
            ecrases: BTreeSet::new(),
            destinations: BTreeMap::new(),
            lecture_departs: Lecture::new(maintenant),
            lecture_arrivees: Lecture::new(maintenant),
            lecture_parcours: Lecture::new(maintenant),
            en_cours: None,
            derniere: None,
            hors_ligne: None,
            pret: false,
        }
    }

    /// Nouveau suivi de la même gare moins d'une minute après le précédent : la
    /// dernière réponse sert encore, sans nouvelle requête avant la minute.
    pub fn reprendre(self, id_api: u32, voie: &str, bini: bool, maintenant: i64) -> Suivi {
        let recente = self.lecture_departs.derniere.is_some_and(|d| (0..PERIODE).contains(&(maintenant - d)));
        if self.id_api != id_api || !recente {
            return Suivi::new(id_api, voie, bini, maintenant);
        }
        let mut s = Suivi { voie: voie.to_owned(), pret: false, ..self };
        s.lecture_departs.relancer(maintenant);
        if let Some(h) = &mut s.hors_ligne {
            h.garde = None; // affichage de l'ancien suivi
        }
        if s.lecture_arrivees.derniere.is_some_and(|d| !(0..PERIODE).contains(&(maintenant - d))) {
            s.lecture_arrivees = Lecture::new(maintenant);
            s.terminus.clear();
        }
        s.bini = bini;
        s
    }

    /// BINI automatique permis ou non (case cochée, palette valable) : peut
    /// changer pendant le suivi, et se redit sans effet.
    pub fn regler(&mut self, bini: bool, maintenant: i64) {
        if bini && !self.bini {
            self.lecture_arrivees.relancer(maintenant);
        }
        self.bini = bini;
        if let Some(h) = self.hors_ligne.as_mut().filter(|h| !bini && h.garde.as_ref().is_some_and(|e| e.terminus)) {
            h.garde = None;
        }
    }

    /// Une réponse est attendue.
    pub fn en_attente(&self) -> bool {
        self.en_cours.is_some()
    }

    /// La réponse attendue ne viendra plus : à l'appelant de rendre un échec.
    pub fn sans_reponse(&self, maintenant: i64) -> bool {
        self.en_cours.as_ref().is_some_and(|(_, envoi)| (maintenant - envoi).abs() > ATTENTE_REPONSE)
    }

    pub fn voie(&self) -> &str {
        &self.voie
    }

    /// Dernière réponse valable des départs, et prochaine requête.
    pub fn dates(&self) -> (Option<i64>, i64) {
        (self.lecture_departs.reussie, self.lecture_departs.prochaine)
    }

    // -------------------------------------------------------- requêtes
    /// La requête à envoyer maintenant, s'il y en a une. Une seule à la fois ;
    /// sa réponse est attendue par [`Suivi::recevoir`].
    pub fn demande(&mut self, maintenant: i64) -> Option<Demande> {
        let trop_tot = self.derniere.is_some_and(|d| (0..ESPACEMENT).contains(&(maintenant - d)));
        if self.en_cours.is_some() || trop_tot {
            return None;
        }
        let demande = if self.lecture_departs.due(maintenant) {
            let attendus = self.departs.iter().filter(|t| t.reel + DUREE_DEPART > maintenant);
            let (depuis, limite) = self.lecture_departs.fenetre(maintenant, attendus.map(|t| t.prevu).min());
            self.lecture_departs.envoyee(maintenant);
            Demande::Departs { depuis, limite }
        } else if self.hors_ligne.is_some() || self.lecture_departs.reussie.is_none() {
            return None; // une seule sorte d'essai tant que l'horaire ne répond pas
        } else if self.bini && self.lecture_arrivees.due(maintenant) {
            let attendus = self.terminus.iter().filter(|t| t.reel > maintenant);
            let (depuis, limite) = self.lecture_arrivees.fenetre(maintenant, attendus.map(|t| t.prevu).min());
            self.lecture_arrivees.envoyee(maintenant);
            Demande::Arrivees { depuis, limite }
        } else if self.lecture_parcours.due(maintenant) {
            let parcours = self.a_verifier(maintenant)?;
            self.lecture_parcours.envoyee(maintenant);
            Demande::Parcours(parcours)
        } else {
            return None;
        };
        self.derniere = Some(maintenant);
        self.en_cours = Some((demande.clone(), maintenant));
        Some(demande)
    }

    /// Prochain terminus de notre voie qui n'est pas encore arrivé.
    fn terminus_attendu(&self, maintenant: i64) -> Option<&Train> {
        self.terminus.iter().filter(|t| t.reel > maintenant && meme_voie(&t.voie, &self.voie)).min_by_key(|t| t.reel)
    }

    /// Train affiché ou suivant dont la destination reste à vérifier.
    fn a_verifier(&self, maintenant: i64) -> Option<Parcours> {
        let restants = self.file(&self.voie, false).into_iter().filter(|e| e.train.reel + DUREE_DEPART > maintenant);
        let inconnue = |e: Entree| e.train.destination_a_verifier().filter(|p| !self.destinations.contains_key(p)).cloned();
        restants.take(2).find_map(inconnue)
    }

    /// Réponse de la requête en cours, ou pourquoi il n'y en a pas.
    pub fn recevoir(&mut self, maintenant: i64, reponse: Result<&[u8], Message>) -> Nouvelle {
        let Some((demande, _)) = self.en_cours.take() else { return Nouvelle::Rien };
        let reponse = reponse.map_err(Panne::Passagere);
        match demande {
            Demande::Departs { .. } => match reponse.and_then(|corps| analyser(corps, self.id_api)) {
                Ok(tableau) => {
                    self.lecture_departs.recue(maintenant, &tableau.trains);
                    self.ecraser(maintenant); // d'après l'ancienne file, avant de l'oublier
                    self.departs = tableau.trains;
                    for t in &mut self.departs {
                        t.reel = t.reel.max(t.prevu); // « -2 min » : on ne part pas avant l'heure
                    }
                    let connus: BTreeSet<&Parcours> = self.departs.iter().filter_map(|t| t.parcours.as_ref()).collect();
                    self.destinations.retain(|p, _| connus.contains(p));
                    match self.hors_ligne.take() {
                        Some(_) => Nouvelle::Reprise,
                        None => Nouvelle::Rien,
                    }
                }
                Err(Panne::GareInconnue) if self.lecture_departs.reussie.is_none() => Nouvelle::GareInconnue,
                Err(panne) => {
                    self.lecture_departs.echouee(maintenant);
                    if self.hors_ligne.is_some() {
                        return Nouvelle::Rien;
                    }
                    let garde = self.vue(maintenant).entree; // ce que le tableau montre
                    self.hors_ligne = Some(HorsLigne { raison: panne.message(), garde });
                    Nouvelle::HorsLigne(panne.message())
                }
            },
            // sans arrivées ni parcours, les départs restent justes : le suivi continue
            Demande::Arrivees { depuis, .. } => {
                match reponse.and_then(|corps| analyser(corps, self.id_api)) {
                    Ok(tableau) => {
                        self.lecture_arrivees.recue(maintenant, &tableau.trains);
                        self.noter_arrivees(maintenant, depuis, tableau);
                        self.lecture_arrivees.prochaine = self.prochaines_arrivees(maintenant);
                    }
                    Err(_) => self.lecture_arrivees.echouee(maintenant),
                }
                Nouvelle::Rien
            }
            Demande::Parcours(p) => {
                let train = self.departs.iter().find(|t| t.parcours.as_ref() == Some(&p));
                let destination = train.map(|t| t.destination.clone()).unwrap_or_default();
                match reponse.and_then(|corps| destination_depassee(corps, self.id_api, &destination)) {
                    Ok(depassee) => {
                        self.destinations.insert(p, depassee);
                        self.lecture_parcours.recue(maintenant, &[]);
                    }
                    Err(_) => self.lecture_parcours.echouee(maintenant),
                }
                Nouvelle::Rien
            }
        }
    }

    /// Met à jour les terminus. Un train finit ici si sa liste d'arrêts n'a que
    /// notre gare **et** si `to` est notre gare : une liste d'un seul arrêt avec
    /// une autre destination est un train qui change de numéro et repart. Une gare
    /// sans nom (jamais vu) ne prouve rien.
    fn noter_arrivees(&mut self, maintenant: i64, depuis: i64, tableau: Tableau) {
        let Tableau { gare, trains } = tableau;
        let horizon = trains.iter().map(|t| t.prevu).max().unwrap_or(depuis);
        let finit = |t: &Train| t.arrets.is_empty() && !gare.is_empty() && t.destination == gare;
        let (finis, passages): (Vec<Train>, Vec<Train>) = trains.into_iter().partition(finit);
        // deux rames réunies : l'autre partie du train repart, on peut y monter
        let repart = |t: &Train| passages.iter().any(|p| p.reel == t.reel && meme_voie(&p.voie, &t.voie));
        let lus: Vec<Train> =
            finis.into_iter().filter(|t| !t.supprime && !repart(t) && !self.ecrases.contains(&t.cle())).collect();
        // une fois arrivé, un train perd vite son temps réel : garder le dernier connu
        let connu = |t: &Train| self.terminus.iter().any(|c| c.cle() == t.cle() && c.reel <= maintenant && c.retard.is_some());
        let lus: Vec<Train> = lus.into_iter().filter(|t| t.retard.is_some() || !connu(t)).collect();
        let cles: BTreeSet<Cle> = lus.iter().map(Train::cle).collect();
        // arrivé, un train sort des réponses : gardé. Attendu, il devrait y être
        // s'il est dans la fenêtre lue : sinon, il ne vient plus.
        self.terminus.retain(|t| !cles.contains(&t.cle()) && (t.reel <= maintenant || !(depuis..=horizon).contains(&t.prevu)));
        self.terminus.extend(lus);
        self.ecrases.retain(|(prevu, _)| maintenant - prevu < RETARD_MAX);
    }

    /// Chaque minute à l'approche d'un terminus de notre voie, sinon toutes les
    /// 10 minutes ; toujours entre deux lectures des départs.
    fn prochaines_arrivees(&self, maintenant: i64) -> i64 {
        let mut prochaine = maintenant + PERIODE_ARRIVEES;
        if let Some(t) = self.terminus_attendu(maintenant) {
            prochaine = prochaine.min(t.reel - APPROCHE_TERMINUS);
        }
        prochaine = prochaine.max(self.lecture_arrivees.derniere.unwrap_or(maintenant) + PERIODE);
        let ecart = prochaine - self.lecture_departs.derniere.unwrap_or(prochaine);
        prochaine + (DECALAGE_ARRIVEES - ecart).rem_euclid(PERIODE)
    }

    // -------------------------------------------------------- file
    /// Trains de la voie, triés ; partis compris, pour savoir ce qu'ils ont écrasé.
    fn file(&self, voie: &str, avec_terminus: bool) -> Vec<Entree> {
        let ici = |t: &&Train| meme_voie(&t.voie, voie);
        let departs = self.departs.iter().filter(ici).map(|t| Entree { train: t.clone(), terminus: false });
        let terminus = self.terminus.iter().filter(ici).filter(|_| avec_terminus).map(|t| Entree { train: t.clone(), terminus: true });
        let mut file: Vec<Entree> = departs.chain(terminus).collect();
        file.sort_by(|a, b| {
            let cle = |e: &Entree| (e.train.reel, e.terminus, e.train.prevu);
            cle(a).cmp(&cle(b)).then_with(|| a.train.numero.cmp(&b.train.numero))
        });
        file
    }

    /// Oublie les terminus dont un autre train a pris la place, sur chaque voie.
    fn ecraser(&mut self, maintenant: i64) {
        let ecrase = |t: &Train| {
            let file = self.file(&t.voie, true);
            let i = file.iter().position(|e| e.terminus && e.train.cle() == t.cle());
            i.and_then(|i| liberation(&file, i)).is_some_and(|l| l <= maintenant)
        };
        let ecrases: Vec<Cle> = self.terminus.iter().filter(|t| ecrase(t)).map(Train::cle).collect();
        self.terminus.retain(|t| !ecrases.contains(&t.cle()));
        self.ecrases.extend(ecrases);
    }

    /// La première place pas encore libérée.
    fn courant(&self, maintenant: i64, avec_terminus: bool) -> Option<Entree> {
        let file = self.file(&self.voie, avec_terminus);
        let i = (0..file.len()).find(|&i| liberation(&file, i).is_none_or(|l| l > maintenant))?;
        file.into_iter().nth(i)
    }

    /// Un terminus connu serait affiché si BINI était possible : le train montré
    /// est le suivant.
    pub fn terminus_ignore(&self, maintenant: i64) -> bool {
        !self.bini && self.pret && self.courant(maintenant, true).is_some_and(|e| e.terminus)
    }

    /// La destination annoncée est une gare déjà passée (parcours lu).
    pub fn destination_passee(&self, train: &Train) -> bool {
        train.parcours.as_ref().and_then(|p| self.destinations.get(p)) == Some(&true)
    }

    /// Ce que le tableau doit montrer maintenant.
    pub fn vue(&mut self, maintenant: i64) -> Vue {
        if let Some(h) = &self.hors_ligne {
            let (cible, entree, message) = match &h.garde {
                None if !self.pret => (Cible::Attendre, None, h.raison.clone()),
                Some(e) if e.terminus => (Cible::Bini, Some(e.clone()), msg!("gare.hors_ligne_bini")),
                Some(e) if e.train.reel + DUREE_DEPART > maintenant => (Cible::Train, Some(e.clone()), msg!("gare.hors_ligne")),
                _ => (Cible::Bleu, None, msg!("gare.hors_ligne_bleu")),
            };
            return Vue { phase: PhaseGare::HorsLigne, cible, entree, message: Some(message) };
        }
        self.ecraser(maintenant);
        let entree = self.courant(maintenant, self.bini);
        // premier affichage : attendre les arrivées et la destination, pour ne pas
        // montrer un train puis BINI deux secondes après
        self.pret = self.pret
            || self.lecture_departs.reussie.is_some()
                && (!self.bini || self.lecture_arrivees.essayee())
                && (self.lecture_parcours.erreurs > 0 || entree.as_ref().is_none_or(|e| self.verifiee(&e.train)));
        if !self.pret {
            return Vue { phase: PhaseGare::Chargement, cible: Cible::Attendre, entree: None, message: None };
        }
        let (phase, cible, message) = match &entree {
            Some(e) if e.terminus => (PhaseGare::Terminus, Cible::Bini, None),
            Some(_) => (PhaseGare::Train, Cible::Train, None),
            None => (PhaseGare::AucunTrain, Cible::Bleu, Some(self.aucun_train())),
        };
        Vue { phase, cible, entree, message }
    }

    fn verifiee(&self, train: &Train) -> bool {
        train.destination_a_verifier().is_none_or(|p| self.destinations.contains_key(p))
    }

    /// La réponse s'arrête à une certaine heure : ne rien dire d'après.
    fn aucun_train(&self) -> Message {
        match self.departs.iter().map(|t| t.prevu).max() {
            Some(h) => msg!("gare.aucun_train_avant", voie = &self.voie, heure = heure_minute(h)),
            None => msg!("gare.aucun_train", voie = &self.voie),
        }
    }
}

/// Train montré par l'interface.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TrainGare {
    pub nom: String,
    pub destination: String,
    pub heure: String,
    pub retard: Option<i64>,
    pub voie: String,
    pub voie_prevue: Option<String>,
    pub supprime: bool,
    pub terminus: bool,
}

impl From<&Entree> for TrainGare {
    fn from(e: &Entree) -> Self {
        let t = &e.train;
        TrainGare {
            nom: t.nom(),
            destination: t.destination.clone(),
            heure: format!("{:02}:{:02}", t.heure.0, t.heure.1),
            retard: t.retard,
            voie: t.voie.clone(),
            voie_prevue: t.voie_prevue.clone(),
            supprime: t.supprime,
            terminus: e.terminus,
        }
    }
}

// ------------------------------------------------------------ textes
/// Lettre sans accent, en minuscule. Les autres signes restent : un œil ou un
/// logo imprimé change le sens d'une palette.
fn sans_accent(c: char) -> &'static str {
    match c {
        'à' | 'â' | 'ä' | 'á' | 'ã' | 'å' => "a",
        'ç' => "c",
        'è' | 'é' | 'ê' | 'ë' => "e",
        'ì' | 'í' | 'î' | 'ï' => "i",
        'ñ' => "n",
        'ò' | 'ó' | 'ô' | 'ö' | 'õ' => "o",
        'ù' | 'ú' | 'û' | 'ü' => "u",
        'ÿ' => "y",
        'œ' => "oe",
        'æ' => "ae",
        'ß' => "ss",
        _ => "",
    }
}

/// Mots d'un texte, sans casse ni ponctuation, avec ou sans accents :
/// « Genève-Aéroport » et « Genève Aéroport » donnent les mêmes.
fn mots(texte: &str, accents: bool) -> Vec<String> {
    let mut simple = String::with_capacity(texte.len());
    for c in texte.chars().flat_map(char::to_lowercase) {
        match sans_accent(c) {
            _ if c.is_whitespace() || "-–—/.,;:'’()".contains(c) => simple.push(' '),
            base if !accents && !base.is_empty() => simple.push_str(base),
            _ => simple.push(c),
        }
    }
    simple.split_whitespace().map(str::to_owned).collect()
}

/// Texte d'une seule pièce : « IR 90 » = « IR90 », « S 7 » = « S7 ».
fn compact(texte: &str) -> String {
    mots(texte, false).concat()
}

/// Même gare, écrite autrement par l'API et sur les palettes. Jamais une
/// ressemblance : un autre nom de la même gare, ou le nom sans ce qui la précise.
const EQUIVALENCES: [(&str, &str); 2] = [
    ("Yverdon-les-Bains", "Yverdon"), // nom court de la même gare
    ("Paris Gare de Lyon", "Paris"),  // l'API ajoute la gare à la ville
];

/// Cantons ajoutés par l'API aux noms qui existent deux fois (« Brugg AG »).
const CANTONS: [&str; 26] = [
    "ZH", "BE", "LU", "UR", "SZ", "OW", "NW", "GL", "ZG", "FR", "SO", "BS", "BL", "SH", "AR", "AI", "SG", "GR", "AG", "TG", "TI", "VD", "VS",
    "NE", "GE", "JU",
];

/// Écritures d'une gare admises sur une palette.
struct Nom {
    /// Sans accents, par ordre de préférence.
    simples: Vec<Vec<String>>,
    /// Sans le canton : les accents comptent alors (Brügg BE n'est pas Brugg AG).
    sans_canton: Option<Vec<String>>,
}

impl Nom {
    /// Le nom exact ; la table ; un des deux noms d'une gare bilingue
    /// (« Biel/Bienne ») ; sans la précision entre parenthèses
    /// (« St-Gingolph (Suisse) ») ; sans le canton.
    fn new(gare: &str) -> Nom {
        let mut textes = vec![gare];
        textes.extend(EQUIVALENCES.iter().filter(|(api, _)| *api == gare).map(|(_, palette)| *palette));
        if let Some((a, b)) = gare.split_once('/') {
            textes.extend([a, b]);
        }
        if let Some((nom, _)) = gare.split_once(" (").filter(|_| gare.ends_with(')')) {
            textes.push(nom);
        }
        let canton = gare.rsplit_once(' ').filter(|(_, c)| CANTONS.contains(c));
        Nom {
            simples: textes.into_iter().map(|t| mots(t, false)).filter(|m| !m.is_empty()).collect(),
            sans_canton: canton.map(|(nom, _)| mots(nom, true)),
        }
    }

    /// Nombre de mots de `simple` (sans accents) pris par ce nom, au début.
    /// `accentues` : les mêmes mots avec leurs accents.
    fn debut(&self, simple: &[String], accentues: &[String]) -> Vec<usize> {
        let mut longueurs: Vec<usize> = self.simples.iter().filter(|n| simple.starts_with(n)).map(Vec::len).collect();
        longueurs.extend(self.sans_canton.iter().filter(|n| accentues.starts_with(n)).map(Vec::len));
        longueurs.sort_by_key(|&l| Reverse(l));
        longueurs.dedup();
        longueurs
    }

    fn est(&self, texte: &str) -> bool {
        let (simple, accentues) = (mots(texte, false), mots(texte, true));
        self.debut(&simple, &accentues).contains(&simple.len())
    }
}

/// Noms imprimés des catégories dont la palette n'écrit pas que le sigle.
const CATEGORIES: [(&str, &str); 3] = [("R", "Regio"), ("RE", "Regio Express"), ("EXT", "Train spécial")];

/// Palettes qui annoncent une suppression, si le fichier du tableau n'en désigne
/// pas (`Panneau::suppression`) : dans le module de retard, sinon dans une
/// remarque, sinon à la place de la catégorie.
const SUPPRESSION: [&str; 3] = ["Suppression", "Train supprimé", "Zug fällt aus"];

/// Position d'un train dans le module de catégorie : le libellé exact
/// (« IR 90 »), puis la palette de famille désignée par le fichier du tableau,
/// puis la famille par son texte (« IR », « R Regio »). À libellé égal, une
/// palette valable passe avant une obsolète.
fn position_categorie(m: &ModulePanneau, t: &Train) -> Option<usize> {
    let sigle = compact(&t.categorie);
    if sigle.is_empty() {
        return None;
    }
    let nom = CATEGORIES.iter().find(|(s, _)| *s == t.categorie).map(|(_, n)| compact(n));
    // « S7 », ou « S7 » dans la zone gauche et le nom de la catégorie à côté
    let formes = |libelle: String| {
        let avec_nom = nom.as_ref().map(|n| format!("{libelle}{n}"));
        std::iter::once(libelle).chain(avec_nom).collect::<Vec<_>>()
    };
    let exactes = t.ligne.as_ref().map(|l| formes(compact(&format!("{sigle}{l}")))).unwrap_or_default();
    let mut famille = formes(sigle);
    famille.extend(nom.clone());
    let chercher = |formes: &[String]| m.chercher(|texte| formes.contains(&compact(texte)));
    chercher(&exactes).or_else(|| m.familles.get(&t.categorie).copied()).or_else(|| chercher(&famille))
}

/// Minutes d'une palette de retard : « env. 5 minutes plus tard ». La langue ne
/// compte pas : un seul nombre, suivi de « min… ».
fn minutes_imprimees(texte: &str) -> Option<i64> {
    let debut = texte.find(|c: char| c.is_ascii_digit())?;
    let reste = &texte[debut..];
    let fin = reste.find(|c: char| !c.is_ascii_digit())?;
    let (n, suite) = reste.split_at(fin);
    let suite = suite.trim_start().to_lowercase();
    (suite.starts_with("min") && !suite.contains(|c: char| c.is_ascii_digit())).then(|| n.parse().ok()).flatten()
}

/// Comme en gare, un retard plus court (en minutes) n'est pas montré : module au
/// bleu. Le bandeau de l'interface le dit (`RETARD_MONTRE` de vues/suivi.ts).
const RETARD_MONTRE: i64 = 3;

/// La palette la plus proche du retard, la plus petite à égalité ; au-delà du
/// maximum, la plus grande.
fn position_retard(m: &ModulePanneau, minutes: i64) -> Option<usize> {
    let palettes = m.textes.iter().filter_map(|(&p, t)| Some((p, minutes_imprimees(t)?)));
    palettes.min_by_key(|&(p, n)| ((n - minutes).abs(), n, m.est_obsolete(p), p)).map(|(p, _)| p)
}

// ------------------------------------------------------------ composition
/// Positions d'un train sur un tableau.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Composee {
    pub positions: Vec<i32>,
    /// Informations sans palette : leur module est au bleu.
    pub manques: Vec<Message>,
    /// Palettes obsolètes employées, faute de palette valable au même texte.
    pub obsoletes: Vec<PaletteVisee>,
}

/// Un module via et ce que ses palettes couvrent : (position, arrêts).
type Couvertures<'a> = (&'a ModulePanneau, Vec<(usize, Vec<usize>)>);

/// Choix des palettes via à partir d'un module, et ce qui le départage.
#[derive(Clone, Debug, Default)]
struct ChoixVia {
    arrets: Vec<usize>,
    obsoletes: usize,
    /// (rang du module, position).
    palettes: Vec<(usize, usize)>,
}

impl ChoixVia {
    /// Du meilleur au moins bon, dans cet ordre :
    /// 1. le plus d'arrêts ;
    /// 2. le moins de palettes obsolètes ;
    /// 3. le dernier arrêt le plus loin (« Lausanne » plutôt que « Martigny ») ;
    /// 4. le plus de modules employés (une gare par module, si possible) ;
    /// 5. les autres arrêts, les plus proches d'abord ;
    /// 6. les premiers modules, puis les plus petites positions.
    #[allow(clippy::type_complexity)]
    fn cle(&self) -> (Reverse<usize>, usize, Reverse<Option<usize>>, Reverse<usize>, &[usize], &[(usize, usize)]) {
        (
            Reverse(self.arrets.len()),
            self.obsoletes,
            Reverse(self.arrets.last().copied()),
            Reverse(self.palettes.len()),
            &self.arrets,
            &self.palettes,
        )
    }
}

/// Arrêts nommés par une palette (« Sion Lausanne »), dans l'ordre du parcours :
/// tout le texte doit être fait de noms de gares desservies.
fn arrets_nommes(simple: &[String], accentues: &[String], noms: &[Nom], premier: usize) -> Option<Vec<usize>> {
    if simple.is_empty() {
        return Some(Vec::new());
    }
    (premier..noms.len()).find_map(|i| {
        noms[i].debut(simple, accentues).into_iter().find_map(|n| {
            let mut suite = arrets_nommes(&simple[n..], &accentues[n..], noms, i + 1)?;
            suite.insert(0, i);
            Some(suite)
        })
    })
}

/// Meilleur choix pour les modules `modules`, après l'arrêt `premier` : chaque
/// arrêt au plus une fois, dans l'ordre du parcours d'un module au suivant.
fn choisir_via(modules: &[Couvertures], premier: usize, connus: &mut BTreeMap<(usize, usize), ChoixVia>) -> ChoixVia {
    let Some(((m, palettes), suite)) = modules.split_first() else { return ChoixVia::default() };
    if let Some(c) = connus.get(&(modules.len(), premier)) {
        return c.clone();
    }
    let mut meilleur = choisir_via(suite, premier, connus); // module au bleu
    for (position, arrets) in palettes.iter().filter(|(_, a)| a[0] >= premier) {
        let reste = choisir_via(suite, arrets[arrets.len() - 1] + 1, connus);
        let choix = ChoixVia {
            arrets: arrets.iter().copied().chain(reste.arrets).collect(),
            obsoletes: reste.obsoletes + usize::from(m.est_obsolete(*position)),
            palettes: std::iter::once((m.rang, *position)).chain(reste.palettes).collect(),
        };
        if choix.cle() < meilleur.cle() {
            meilleur = choix;
        }
    }
    connus.insert((modules.len(), premier), meilleur.clone());
    meilleur
}

/// Compose un train pour un tableau : seulement des textes exacts. À texte
/// égal, la palette valable ; l'obsolète si elle est seule.
///
/// `voie` : la voie suivie. `destination_passee` : `to` est une gare que le
/// train a déjà desservie ([`Suivi::destination_passee`]).
pub fn composer(panneau: &Panneau, train: &Train, voie: &str, destination_passee: bool) -> Composee {
    let mut c = Composee { positions: panneau.neutres(), manques: Vec::new(), obsoletes: Vec::new() };
    // deux trains superposés : seulement le bloc du haut
    let seconde_heure = panneau.modules.iter().filter(|m| m.fonction == Fonction::Heure).map(|m| m.ligne).filter(|&l| l > 0).min();
    let modules = |f: Fonction| {
        let dans_le_bloc = move |m: &&ModulePanneau| m.fonction == f && seconde_heure.is_none_or(|l| m.ligne < l);
        let mut v: Vec<&ModulePanneau> = panneau.modules.iter().filter(dans_le_bloc).collect();
        v.sort_by_key(|m| (m.ligne, m.x_mm)); // ordre de lecture sur la façade
        v
    };
    let module = |f: Fonction| modules(f).first().copied();
    let poser = |c: &mut Composee, m: &ModulePanneau, position: usize| c.positions[m.rang] = position as i32;
    let manque = |m: &ModulePanneau, texte: Param| msg!("gare.sans_palette", module = &m.nom, texte = texte);

    let (heure, minute) = train.heure;
    for (f, position, texte) in [
        (Fonction::Heure, panneau.position_heure(heure), heure.to_string()),
        (Fonction::Minute, panneau.position_minute(minute), format!("{minute:02}")),
    ] {
        if let Some(m) = module(f) {
            match position {
                Some(p) => poser(&mut c, m, p),
                None => c.manques.push(manque(m, texte.into())),
            }
        }
    }

    if let Some(m) = module(Fonction::Categorie) {
        match position_categorie(m, train) {
            Some(p) => poser(&mut c, m, p),
            None => c.manques.push(manque(m, train.nom().into())),
        }
    }

    // train amené sur notre voie : « départ voie 3 », si la palette existe
    let numero = numeros(voie).first().map_or(voie.to_owned(), u32::to_string);
    let depart = compact(&format!("départ voie {numero}"));
    if train.voie_prevue.is_some() {
        let trouvee = modules(Fonction::Remarque).into_iter().find_map(|m| Some((m, m.chercher(|t| compact(t) == depart)?)));
        if let Some((m, p)) = trouvee {
            poser(&mut c, m, p);
        }
    }

    let retard = module(Fonction::Retard);
    // module pris par l'annonce d'une suppression, quelle que soit sa fonction
    let mut annonce = None;
    if train.supprime {
        // désignées par le fichier : la première valable, sinon la première
        let designees = panneau.suppression.iter().filter_map(|v| {
            let m = panneau.module(&v.module).filter(|m| seconde_heure.is_none_or(|l| m.ligne < l))?;
            Some((m, v.position))
        });
        let designee = designees.min_by_key(|(m, p)| m.est_obsolete(*p));
        let par_texte = |m: &ModulePanneau| SUPPRESSION.iter().find_map(|s| m.chercher(|t| compact(t) == compact(s)));
        let mut candidats = [Fonction::Retard, Fonction::Remarque, Fonction::Categorie].into_iter().flat_map(modules);
        match designee.or_else(|| candidats.find_map(|m| Some((m, par_texte(m)?)))) {
            Some((m, p)) => {
                poser(&mut c, m, p);
                annonce = Some(m.rang);
            }
            None => c.manques.push(sans_place(retard, msg!("gare.supprime"))),
        }
    } else if let Some(minutes) = train.retard.filter(|&r| r >= RETARD_MONTRE) {
        match retard.and_then(|m| Some((m, position_retard(m, minutes)?))) {
            Some((m, p)) => poser(&mut c, m, p),
            None => c.manques.push(sans_place(retard, msg!("gare.retard", minutes = minutes))),
        }
    }

    if let Some(m) = module(Fonction::Destination).filter(|m| annonce != Some(m.rang)) {
        let nom = Nom::new(&train.destination);
        match m.chercher(|t| nom.est(t)) {
            _ if destination_passee => c.manques.push(msg!("gare.destination_passee", texte = &train.destination)),
            Some(p) => poser(&mut c, m, p),
            None => c.manques.push(manque(m, (&train.destination).into())),
        }
    }

    // arrêts entre notre gare et la destination ; tous si elle est plus loin
    let fin = train.arrets.iter().position(|a| *a == train.destination).unwrap_or(train.arrets.len());
    let arrets = &train.arrets[..fin];
    let noms: Vec<Nom> = arrets.iter().map(|a| Nom::new(a)).collect();
    let vias: Vec<Couvertures> = modules(Fonction::Via)
        .into_iter()
        .filter(|m| annonce != Some(m.rang))
        .map(|m| {
            let nommes = |t: &str| arrets_nommes(&mots(t, false), &mots(t, true), &noms, 0).filter(|a| !a.is_empty());
            (m, m.textes.iter().filter_map(|(&p, t)| Some((p, nommes(t)?))).collect())
        })
        .collect();
    let choix = choisir_via(&vias, 0, &mut BTreeMap::new());
    for (rang, position) in &choix.palettes {
        c.positions[*rang] = *position as i32;
    }
    if let Some((m, _)) = vias.first().filter(|_| choix.palettes.is_empty() && !arrets.is_empty()) {
        c.manques.push(manque(m, liste(arrets.iter(), VIRGULE)));
    }

    let employees = panneau.modules.iter().map(|m| (m, c.positions[m.rang] as usize));
    c.obsoletes = employees
        .filter(|(m, p)| m.est_obsolete(*p))
        .map(|(m, position)| PaletteVisee { module: m.cle.clone(), position })
        .collect();
    c
}

/// Retard ou suppression sans palette ; le tableau peut ne pas avoir de module.
fn sans_place(m: Option<&ModulePanneau>, texte: Message) -> Message {
    match m {
        Some(m) => msg!("gare.sans_palette", module = &m.nom, texte = texte),
        None => msg!("gare.sans_module", texte = texte),
    }
}
