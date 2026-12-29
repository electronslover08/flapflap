//! Préférences de l'application : `preferences.json`, dans le même dossier que
//! `reglages.json` (avec `--reglages <f>` : le dossier de `<f>`). Tout ce qui
//! n'est pas partagé avec l'interface Python va ici ; `reglages.json` garde son
//! schéma 1 sans clé ajoutée.
//!
//! Une seule source pour les clés, types, valeurs par défaut, plages et
//! sections : `app/preferences/schema.json`, lu aussi par l'interface.
//! Lecture tolérante, comme `reglages.rs` : une valeur invalide est remplacée
//! par sa valeur par défaut et signalée, les autres sont gardées ; une clé
//! inconnue est ignorée et signalée ; un fichier illisible, corrompu ou d'un
//! schéma futur est d'abord copié à côté (sauvegarde), puis les valeurs par
//! défaut s'appliquent, sans plantage. Écriture atomique.
//!
//! Le vrai matériel et le simulateur ouvrent le même fichier : chaque instance
//! n'y écrit que ce qu'elle a changé ([`Registre`]). Une valeur qui n'a pas pu
//! être lue n'est jamais remplacée par son défaut : pour le tableau choisi, ce
//! serait Sierre, où l'écriture dans les modules est permise.

use crate::apparence::{self, est_hex, est_id};
use crate::message::Message;
use crate::msg;
use crate::json_strict;
use crate::panneau::{est_cle_module, est_cle_ordre, est_id_panneau, ChoixPanneau, ID_A_CHOISIR, MODULES_MAX};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

const SCHEMA: &str = include_str!("../../../preferences/schema.json");
pub const FICHIER: &str = "preferences.json";
/// Fichier des préférences en mode `--simulateur` : le même (décision C10).
pub const FICHIER_SIMULATEUR: &str = FICHIER;

#[derive(Clone, Debug, Deserialize)]
pub struct DefReglage {
    pub cle: String,
    pub section: String,
    #[serde(rename = "type")]
    pub genre: String,
    #[serde(default)]
    pub valeurs: Vec<Value>,
    pub min: Option<i64>,
    pub max: Option<i64>,
    pub defaut: Value,
    /// État mémorisé par l'application (position de la fenêtre…), pas un
    /// réglage : jamais exporté (ni montré, ni réinitialisé côté interface).
    #[serde(default)]
    pub etat: bool,
}

#[derive(Deserialize)]
struct Schema {
    schema_version: u64,
    reglages: Vec<DefReglage>,
}

fn schema() -> &'static Schema {
    static S: OnceLock<Schema> = OnceLock::new();
    S.get_or_init(|| serde_json::from_str(SCHEMA).expect("app/preferences/schema.json illisible"))
}

/// Version courante du schéma des préférences.
pub fn version() -> u64 {
    schema().schema_version
}

pub fn definitions() -> &'static [DefReglage] {
    &schema().reglages
}

pub fn definition(cle: &str) -> Option<&'static DefReglage> {
    definitions().iter().find(|d| d.cle == cle)
}

/// Valeur d'une clé à points (« apparence.accent ») dans un objet imbriqué.
pub fn obtenir<'a>(v: &'a Value, cle: &str) -> Option<&'a Value> {
    cle.split('.').try_fold(v, |acc, k| acc.get(k))
}

fn placer(v: &mut Value, cle: &str, valeur: Value) {
    let mut acc = v;
    let mut morceaux = cle.split('.').peekable();
    while let Some(k) = morceaux.next() {
        if !acc.is_object() {
            *acc = Value::Object(Map::new());
        }
        let o = acc.as_object_mut().expect("objet");
        if morceaux.peek().is_none() {
            o.insert(k.to_owned(), valeur);
            return;
        }
        acc = o.entry(k).or_insert_with(|| Value::Object(Map::new()));
    }
}

/// Toutes les préférences à leur valeur par défaut.
pub fn defauts() -> Value {
    let mut v = json!({ "schema_version": version() });
    for d in definitions() {
        placer(&mut v, &d.cle, d.defaut.clone());
    }
    v
}

fn court(v: &Value) -> String {
    let t = v.to_string();
    if t.chars().count() <= 60 {
        t
    } else {
        format!("{}…", t.chars().take(59).collect::<String>())
    }
}

/// Valeur valide pour sa définition (normalisée), ou None. Les jeux
/// personnalisés invalides sont retirés un par un, chacun signalé.
fn valider_valeur(d: &DefReglage, v: &Value, messages: &mut Vec<Message>) -> Option<Value> {
    match d.genre.as_str() {
        "booleen" => v.as_bool().map(Value::Bool),
        "choix" => d.valeurs.iter().find(|x| *x == v).cloned(),
        "entier" => v
            .as_i64()
            .filter(|n| d.min.is_none_or(|m| *n >= m) && d.max.is_none_or(|m| *n <= m))
            .map(Value::from),
        "texte" => v.as_str().filter(|s| d.max.is_none_or(|m| s.chars().count() as i64 <= m) && !s.chars().any(char::is_control)).map(Value::from),
        "jeu" => v.as_str().filter(|s| est_id(s)).map(Value::from),
        "accent" => v
            .as_str()
            .filter(|s| *s == "jeu" || *s == "systeme" || est_hex(s))
            .map(|s| Value::from(if est_hex(s) { s.to_ascii_lowercase() } else { s.to_owned() })),
        "fenetre" => match v {
            Value::Null => Some(Value::Null),
            Value::Object(o) => {
                let n = |k: &str| o.get(k).and_then(Value::as_i64);
                match (n("x"), n("y"), n("largeur"), n("hauteur"), o.get("agrandie").and_then(Value::as_bool)) {
                    (Some(x), Some(y), Some(l), Some(h), Some(a)) if (200..=20_000).contains(&l) && (150..=20_000).contains(&h) && x.abs() < 100_000 && y.abs() < 100_000 => {
                        Some(json!({ "x": x, "y": y, "largeur": l, "hauteur": h, "agrandie": a }))
                    }
                    _ => None,
                }
            }
            _ => None,
        },
        "jeux" => {
            let liste = v.as_array()?;
            let mut gardes: Vec<Value> = Vec::new();
            let mut ids = BTreeSet::new();
            for (i, j) in liste.iter().enumerate() {
                if d.max.is_some_and(|m| gardes.len() as i64 >= m) {
                    messages.push(msg!("preferences.jeu_trop", max = d.max.unwrap_or(0)));
                    break;
                }
                match apparence::valider_jeu(j) {
                    Ok(jeu) if apparence::jeu_fourni(&jeu.id).is_some() || !ids.insert(jeu.id.clone()) => {
                        messages.push(msg!("preferences.jeu_double", id = jeu.id));
                    }
                    Ok(jeu) => gardes.push(serde_json::to_value(jeu).expect("jeu sérialisable")),
                    Err(e) => {
                        let id = j.get("id").and_then(Value::as_str).map_or_else(|| format!("#{}", i + 1), str::to_owned);
                        let premiere = e.into_iter().next().map_or_else(|| crate::message::Param::from(""), Into::into);
                        messages.push(msg!("preferences.jeu_invalide", id = id, erreur = premiere));
                    }
                }
            }
            Some(Value::Array(gardes))
        }
        // tableau choisi : { id, gare, voie | null, type, textes facultatif }
        "panneau" => {
            let o = v.as_object()?;
            let texte = |k: &str, max: usize| o.get(k).and_then(Value::as_str).filter(|t| texte_court(t, max));
            let id = o.get("id").and_then(Value::as_str).filter(|t| est_id_panneau(t))?;
            let gare = texte("gare", GARE_MAX)?;
            let genre = texte("type", TYPE_MAX)?;
            let voie = match o.get("voie")? {
                Value::Null => Value::Null,
                Value::String(t) if texte_court(t, VOIE_MAX) => Value::from(t.as_str()),
                _ => return None,
            };
            let mut choix = json!({ "id": id, "gare": gare, "voie": voie, "type": genre });
            if let Some(textes) = o.get("textes") {
                choix["textes"] = textes.as_bool()?.into();
            }
            Some(choix)
        }
        // compositions des autres tableaux : { id: { module: position | null } }
        "compositions" => {
            let o = v.as_object().filter(|o| d.max.is_none_or(|m| o.len() as i64 <= m))?;
            let valide = o.iter().all(|(id, c)| {
                est_id_panneau(id)
                    && c.as_object().is_some_and(|c| {
                        c.len() <= MODULES_MAX
                            && c.iter().all(|(cle, p)| {
                                est_cle_module(cle) && (p.is_null() || p.as_i64().is_some_and(|n| (POSITION_ABSENTE_MIN..=POSITION_MAX).contains(&n)))
                            })
                    })
            });
            valide.then(|| v.clone())
        }
        // palettes changées à la main : { id: { module: { position: obsolète } } }
        "obsoletes" => {
            let o = v.as_object().filter(|o| d.max.is_none_or(|m| o.len() as i64 <= m))?;
            // « 07 » refusé : deux clés pourraient viser la même palette
            let position = |k: &str| k.parse::<i64>().is_ok_and(|n| n.to_string() == k && (0..POSITION_MAX).contains(&n));
            let palettes = |c: &Value| c.as_object().is_some_and(|c| c.iter().all(|(p, b)| position(p) && b.is_boolean()));
            let modules = |c: &Value| {
                c.as_object().is_some_and(|c| c.len() <= MODULES_MAX && c.iter().all(|(cle, x)| est_cle_module(cle) && palettes(x)))
            };
            o.iter().all(|(id, c)| est_id_panneau(id) && modules(c)).then(|| v.clone())
        }
        // mot de la plaque de voie choisi à la main : { gare: mot }, "" : sans mot
        "mots_voie" => {
            let o = v.as_object().filter(|o| d.max.is_none_or(|m| o.len() as i64 <= m))?;
            o.iter().all(|(gare, mot)| texte_court(gare, GARE_MAX) && d.valeurs.contains(mot)).then(|| v.clone())
        }
        // dispositions acceptées : `Panneau::cle_ordre`
        "cles_ordre" => {
            let liste = v.as_array().filter(|l| d.max.is_none_or(|m| l.len() as i64 <= m))?;
            let mut vues = BTreeSet::new();
            liste.iter().all(|x| x.as_str().is_some_and(|cle| est_cle_ordre(cle) && vues.insert(cle))).then(|| v.clone())
        }
        _ => None,
    }
}

/// Longueurs maximales d'un tableau choisi (caractères) ; mêmes valeurs dans
/// l'interface (`src/preferences.ts`).
pub(crate) const GARE_MAX: usize = 60;
pub(crate) const TYPE_MAX: usize = 30;
pub(crate) const VOIE_MAX: usize = 10;
/// Position enregistrée : -1 (module absent) à 61 (dernière de 62).
const POSITION_ABSENTE_MIN: i64 = -1;
const POSITION_MAX: i64 = 61;

pub(crate) fn texte_court(t: &str, max: usize) -> bool {
    !t.trim().is_empty() && t.chars().count() <= max && !t.chars().any(char::is_control)
}

/// Clés des versions précédentes, retirées du schéma : ignorées sans message.
const RETIREES: &[&str] = &["general.conditions_acceptees"];

/// Clés présentes dans le fichier mais absentes du schéma (chemins à points).
fn inconnues(v: &Value, prefixe: &str, sortie: &mut Vec<String>) {
    let Some(o) = v.as_object() else { return };
    for (k, x) in o {
        let cle = if prefixe.is_empty() { k.clone() } else { format!("{prefixe}.{k}") };
        if cle == "schema_version" || RETIREES.contains(&cle.as_str()) || definition(&cle).is_some() {
            continue;
        }
        let est_prefixe = definitions().iter().any(|d| d.cle.starts_with(&format!("{cle}.")));
        if est_prefixe && x.is_object() {
            inconnues(x, &cle, sortie);
        } else {
            sortie.push(cle);
        }
    }
}

/// Clés dont la valeur existe mais n'a pas pu être lue.
type NonLues = BTreeSet<&'static str>;

fn toutes_les_cles() -> NonLues {
    definitions().iter().map(|d| d.cle.as_str()).collect()
}

enum Place<'a> {
    Valeur(&'a Value),
    Absente,
    /// Une section qui la contient n'est pas un objet (« "panneau": 3 »).
    Perdue,
}

fn chercher<'a>(brut: &'a Value, cle: &str) -> Place<'a> {
    let mut acc = brut;
    for k in cle.split('.') {
        let Some(o) = acc.as_object() else { return Place::Perdue };
        let Some(x) = o.get(k) else { return Place::Absente };
        acc = x;
    }
    Place::Valeur(acc)
}

/// Préférences lues -> (préférences complètes et valides, messages).
pub fn valider(brut: &Value) -> (Value, Vec<Message>) {
    let (v, messages, _) = valider_detail(brut);
    (v, messages)
}

fn valider_detail(brut: &Value) -> (Value, Vec<Message>, NonLues) {
    let mut messages = Vec::new();
    let mut non_lues = NonLues::new();
    if !brut.is_object() {
        return (defauts(), vec![msg!("preferences.erreur.objet")], toutes_les_cles());
    }
    let mut v = defauts();
    for d in definitions() {
        let x = match chercher(brut, &d.cle) {
            Place::Valeur(x) => x,
            Place::Absente => continue,
            Place::Perdue => {
                non_lues.insert(&d.cle); // signalée plus bas : section inconnue
                continue;
            }
        };
        match valider_valeur(d, x, &mut messages) {
            Some(ok) => placer(&mut v, &d.cle, ok),
            None => {
                non_lues.insert(&d.cle);
                messages.push(msg!("preferences.invalide", cle = &d.cle, valeur = court(x), defaut = court(&d.defaut)));
            }
        }
    }
    // un jeu choisi doit exister (fourni ou personnalisé)
    let perso: Vec<String> = obtenir(&v, "apparence.jeux_perso")
        .and_then(Value::as_array)
        .map(|l| l.iter().filter_map(|j| j.get("id").and_then(Value::as_str).map(str::to_owned)).collect())
        .unwrap_or_default();
    for d in definitions().iter().filter(|d| d.genre == "jeu") {
        let id = obtenir(&v, &d.cle).and_then(Value::as_str).unwrap_or_default().to_owned();
        if apparence::jeu_fourni(&id).is_none() && !perso.contains(&id) {
            messages.push(msg!("preferences.jeu_absent", cle = &d.cle, id = id, defaut = court(&d.defaut)));
            placer(&mut v, &d.cle, d.defaut.clone());
            non_lues.insert(&d.cle);
        }
    }
    let mut autres = Vec::new();
    inconnues(brut, "", &mut autres);
    for cle in autres {
        messages.push(msg!("preferences.inconnue", cle = cle));
    }
    (v, messages, non_lues)
}

/// Étape de migration : passe un fichier de la version `n` à `n + 1`.
pub type Etape = fn(Value) -> (Value, Vec<Message>);

/// Étapes connues, par version de départ. Schéma 1 : aucune ; une version 2
/// ajoutera `(1, v1_vers_v2)` et son test (renommer une clé, changer un type).
const ETAPES: &[(u64, Etape)] = &[];

/// Mise à niveau d'un fichier d'un schéma plus ancien vers le schéma courant.
pub fn migrer(v: Value, depuis: u64) -> (Value, Vec<Message>) {
    debug_assert!(depuis <= version());
    migrer_avec(v, depuis, ETAPES)
}

/// Applique dans l'ordre les étapes à partir de `depuis` (tests : étapes injectées).
pub fn migrer_avec(mut v: Value, depuis: u64, etapes: &[(u64, Etape)]) -> (Value, Vec<Message>) {
    let mut messages = Vec::new();
    let mut courante = depuis;
    while let Some((_, etape)) = etapes.iter().find(|(de, _)| *de == courante) {
        let (suivante, m) = etape(v);
        v = suivante;
        messages.extend(m);
        courante += 1;
    }
    (v, messages)
}

/// Fichier « Exporter les paramètres » : préférences et réglages partagés
/// avec Python (reglages.json), pour un autre PC ou une sauvegarde.
pub const FORMAT_EXPORT: &str = "flapflap-parametres";
pub const VERSION_EXPORT: u64 = 1;

/// Contenu d'un export (préférences et réglages déjà validés).
pub fn exporter(preferences: &Value, reglages: &Value) -> Value {
    let mut p = preferences.clone();
    // états propres à ce PC (position de la fenêtre…) : jamais transférés
    for d in definitions().iter().filter(|d| d.etat) {
        let (parent, dernier) = d.cle.rsplit_once('.').unwrap_or(("", d.cle.as_str()));
        let conteneur = if parent.is_empty() { Some(&mut p) } else { parent.split('.').try_fold(&mut p, |acc, k| acc.get_mut(k)) };
        if let Some(o) = conteneur.and_then(Value::as_object_mut) {
            o.remove(dernier);
        }
    }
    json!({ "format": FORMAT_EXPORT, "version": VERSION_EXPORT, "preferences": p, "reglages": reglages })
}

/// Validation d'un fichier exporté, **tout ou rien** : la moindre valeur
/// invalide (ou un format, une version inconnus) refuse l'import, avec les
/// raisons. Préférences d'un schéma plus ancien : migrées d'abord.
pub fn valider_export(v: &Value) -> Result<(Value, crate::reglages::Reglages), Vec<Message>> {
    if v.get("format").and_then(Value::as_str) != Some(FORMAT_EXPORT) {
        return Err(vec![msg!("export.erreur.format", attendu = FORMAT_EXPORT)]);
    }
    match v.get("version").and_then(Value::as_u64) {
        Some(n) if n > VERSION_EXPORT => return Err(vec![msg!("export.erreur.version_future", version = n as i64)]),
        Some(_) => {}
        None => return Err(vec![msg!("export.erreur.version")]),
    }
    let brut = v.get("preferences").cloned().unwrap_or(Value::Null);
    let schema = brut.get("schema_version").and_then(Value::as_u64).unwrap_or(1);
    if schema > version() {
        return Err(vec![msg!("preferences.erreur.version", version = schema as i64, connue = version() as i64)]);
    }
    let (migre, _) = migrer(brut, schema);
    let (preferences, mut erreurs) = valider(&migre);
    let (reglages, autres) = crate::reglages::valider_reglages(v.get("reglages").unwrap_or(&Value::Null));
    erreurs.extend(autres);
    if erreurs.is_empty() {
        Ok((preferences, reglages))
    } else {
        Err(erreurs)
    }
}

pub struct Chargement {
    pub preferences: Value,
    pub messages: Vec<Message>,
    /// Copie du fichier mis de côté (corrompu ou de schéma futur).
    pub sauvegarde: Option<PathBuf>,
    /// Clés dont la valeur enregistrée n'a pas pu être lue, quelle qu'en soit la
    /// raison : leur valeur par défaut n'est pas un choix de l'utilisateur.
    pub non_lues: BTreeSet<&'static str>,
}

enum Fichier {
    Absent,
    /// Objet JSON d'un schéma connu, pas encore validé.
    Lu(Value),
    Refuse { futur: bool, raison: Message },
}

/// Un autre programme (antivirus, sauvegarde) peut tenir le fichier un instant.
const ESSAIS_LECTURE: u32 = 4;
const PAUSE: Duration = Duration::from_millis(50);

fn lire_fichier(chemin: &Path) -> io::Result<Fichier> {
    let mut essai = 1;
    let octets = loop {
        match fs::read(chemin) {
            Ok(o) => break o,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Fichier::Absent),
            Err(e) if essai == ESSAIS_LECTURE => return Err(e),
            Err(_) => std::thread::sleep(PAUSE),
        }
        essai += 1;
    };
    let brut = match json_strict::lire(&octets) {
        Ok(v) if v.is_object() => v,
        Ok(_) => return Ok(Fichier::Refuse { futur: false, raison: msg!("preferences.erreur.objet") }),
        Err(e) => return Ok(Fichier::Refuse { futur: false, raison: msg!("preferences.erreur.json", erreur = e.to_string()) }),
    };
    let version_fichier = version_de(&brut);
    if version_fichier > version() {
        let raison = msg!("preferences.erreur.version", version = version_fichier as i64, connue = version() as i64);
        return Ok(Fichier::Refuse { futur: true, raison });
    }
    Ok(Fichier::Lu(brut))
}

fn version_de(brut: &Value) -> u64 {
    brut.get("schema_version").and_then(Value::as_u64).unwrap_or(1)
}

fn sauvegarder(chemin: &Path, horodatage: &str) -> Option<PathBuf> {
    let nom = format!("{}.sauvegarde-{horodatage}", chemin.file_name()?.to_string_lossy());
    let copie = chemin.with_file_name(nom);
    fs::copy(chemin, &copie).ok().map(|_| copie)
}

/// Lit le fichier ; absent -> défauts sans message ; illisible, corrompu ou
/// d'un schéma futur -> copie de sauvegarde (`…sauvegarde-<horodatage>`),
/// défauts et un message.
pub fn charger(chemin: &Path, horodatage: &str) -> Chargement {
    let perdu = |m: Message, sauvegarde| Chargement { preferences: defauts(), messages: vec![m], sauvegarde, non_lues: toutes_les_cles() };
    match lire_fichier(chemin) {
        Ok(Fichier::Absent) => Chargement { preferences: defauts(), messages: vec![], sauvegarde: None, non_lues: NonLues::new() },
        Ok(Fichier::Lu(brut)) => {
            let depuis = version_de(&brut);
            let (brut, mut messages) = migrer(brut, depuis);
            let (preferences, autres, non_lues) = valider_detail(&brut);
            messages.extend(autres);
            Chargement { preferences, messages, sauvegarde: None, non_lues }
        }
        Ok(Fichier::Refuse { futur, raison }) => {
            let sauvegarde = sauvegarder(chemin, horodatage);
            let s = sauvegarde.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
            let m = if futur {
                msg!("preferences.futur", detail = raison, sauvegarde = s)
            } else {
                msg!("preferences.illisible", detail = raison, sauvegarde = s)
            };
            perdu(m, sauvegarde)
        }
        Err(e) => perdu(msg!("preferences.illisible", detail = e.to_string(), sauvegarde = ""), None),
    }
}

// ------------------------------------------------------------ enregistrement

/// `preferences.json` vu par cette instance. Le vrai matériel et le simulateur
/// l'ouvrent en même temps : l'interface envoie toutes ses valeurs, seules
/// celles qui ont changé depuis son dernier état vont dans le fichier relu.
pub struct Registre {
    chemin: PathBuf,
    suivi: Mutex<Suivi>,
}

struct Suivi {
    /// Dernier état lu ou enregistré par cette instance.
    connues: Value,
    /// Valeurs du fichier jamais lues, et pas encore choisies à nouveau.
    non_lues: NonLues,
    /// Le fichier refusé a déjà sa copie.
    copie: bool,
    /// « Écrit sans verrou » déjà dit.
    sans_verrou: bool,
}

impl Registre {
    pub fn new(chemin: PathBuf, lu: &Chargement) -> Registre {
        let suivi = Suivi { connues: lu.preferences.clone(), non_lues: lu.non_lues.clone(), copie: lu.sauvegarde.is_some(), sans_verrou: false };
        Registre { chemin, suivi: Mutex::new(suivi) }
    }

    /// Enregistre les valeurs changées ; rend les messages des valeurs refusées,
    /// qui ne changent rien au fichier.
    ///
    /// - Valeur abîmée dans le fichier : laissée telle quelle jusqu'à un choix.
    /// - Fichier refusé (corrompu, schéma futur) : copié à côté s'il ne l'est pas
    ///   déjà, puis remplacé. Un tableau qui n'a jamais pu être lu y devient « à
    ///   choisir » ([`ID_A_CHOISIR`]) : le démarrage suivant reste bloqué.
    /// - Rien de changé : le fichier n'est pas touché.
    /// - Tableau choisi : jamais pris ici, voir [`Registre::choisir`].
    pub fn enregistrer(&self, preferences: &Value, horodatage: &str) -> Result<Vec<Message>, Message> {
        let (v, mut messages, refusees) = valider_detail(preferences);
        if let Some(sans_verrou) = self.ecrire(preferences, &v, &refusees, false, horodatage)? {
            let mut suivi = self.suivi();
            if !std::mem::replace(&mut suivi.sans_verrou, true) {
                messages.push(sans_verrou);
            }
        }
        Ok(messages)
    }

    /// Enregistre tout de suite le tableau que l'utilisateur vient de choisir.
    /// Aucun autre chemin ne change cette clé : l'état de l'interface peut être
    /// périmé (page rechargée) ou à son défaut, et ce défaut est Sierre.
    pub fn choisir(&self, cle: &str, choix: &ChoixPanneau, horodatage: &str) -> Result<(), Message> {
        let mut recu = json!({});
        placer(&mut recu, cle, serde_json::to_value(choix).expect("choix sérialisable"));
        let (v, messages, refusees) = valider_detail(&recu);
        match messages.into_iter().next() {
            Some(refus) => Err(self.non_enregistrees(refus)),
            None => self.ecrire(&recu, &v, &refusees, true, horodatage).map(|_| ()),
        }
    }

    /// Dernier état lu ou enregistré : celui d'une page rechargée.
    pub fn connues(&self) -> Value {
        self.suivi().connues.clone()
    }

    fn suivi(&self) -> MutexGuard<'_, Suivi> {
        self.suivi.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn non_enregistrees(&self, erreur: Message) -> Message {
        msg!("preferences.non_enregistrees", chemin = self.chemin.display().to_string(), erreur = erreur)
    }

    /// `choix` : seulement le tableau choisi, même égal à son défaut ; sinon tout
    /// le reste. Rend pourquoi le fichier a été écrit sans verrou, le cas échéant.
    fn ecrire(&self, recues: &Value, v: &Value, refusees: &NonLues, choix: bool, horodatage: &str) -> Result<Option<Message>, Message> {
        let io = |e: io::Error| self.non_enregistrees(msg!("brut", texte = e.to_string()));
        let mut suivi = self.suivi();
        let changees: Vec<(&DefReglage, &Value)> = definitions()
            .iter()
            .filter(|d| (d.genre == "panneau") == choix)
            .filter(|d| !refusees.contains(d.cle.as_str()) && matches!(chercher(recues, &d.cle), Place::Valeur(_)))
            .filter_map(|d| obtenir(v, &d.cle).map(|x| (d, x)))
            .filter(|(d, x)| choix || obtenir(&suivi.connues, &d.cle) != Some(*x))
            .collect();

        // rien de changé : le fichier doit seulement être là
        if changees.is_empty() && !matches!(lire_fichier(&self.chemin).map_err(io)?, Fichier::Absent) {
            return Ok(None);
        }
        fs::create_dir_all(self.chemin.parent().unwrap_or(Path::new("."))).map_err(io)?;
        let (_verrou, sans_verrou) = match verrouiller(&self.chemin) {
            Verrou::Pris(f) => (Some(f), None),
            Verrou::Occupe(chemin) => return Err(self.non_enregistrees(msg!("preferences.verrou_pris", chemin = chemin.display().to_string()))),
            Verrou::Impossible(chemin, e) => (None, Some(msg!("preferences.sans_verrou", chemin = chemin.display().to_string(), erreur = e.to_string()))),
        };
        let (ancien, abimees) = match lire_fichier(&self.chemin).map_err(io)? {
            Fichier::Lu(_) | Fichier::Refuse { .. } if changees.is_empty() => return Ok(None), // écrit entre-temps
            Fichier::Lu(brut) => {
                let depuis = version_de(&brut);
                let brut = migrer(brut, depuis).0;
                let abimees = valider_detail(&brut).2;
                (Some(brut), abimees)
            }
            Fichier::Absent => (None, toutes_les_cles()),
            Fichier::Refuse { .. } => {
                if !suivi.copie && sauvegarder(&self.chemin, horodatage).is_none() {
                    return Err(self.non_enregistrees(msg!("preferences.sans_copie")));
                }
                suivi.copie = true;
                (None, toutes_les_cles())
            }
        };
        let mut nouveau = ancien.clone().unwrap_or_else(|| json!({}));
        nouveau["schema_version"] = version().into();
        for d in definitions() {
            let (cle, valeur) = (d.cle.as_str(), obtenir(&suivi.connues, &d.cle));
            if let Some((_, x)) = changees.iter().find(|(c, _)| c.cle == d.cle) {
                let present = ancien.as_ref().filter(|_| !abimees.contains(cle)).and_then(|a| obtenir(a, cle));
                placer(&mut nouveau, cle, fusionner(d, valeur, x, present));
            } else if let Some(x) = valeur.filter(|_| abimees.contains(cle) && !suivi.non_lues.contains(cle)) {
                placer(&mut nouveau, cle, x.clone()); // perdue dans le fichier, connue ici
            }
        }
        // section ou fichier refait : l'absence du choix voudrait dire Sierre
        for d in definitions().iter().filter(|d| d.genre == "panneau" && abimees.contains(d.cle.as_str())) {
            if matches!(chercher(&nouveau, &d.cle), Place::Absente) {
                placer(&mut nouveau, &d.cle, json!({ "id": ID_A_CHOISIR, "gare": "?", "voie": null, "type": "?" }));
            }
        }
        let texte = serde_json::to_string_pretty(&nouveau).map_err(|e| io(e.into()))?;
        ecrire_texte_atomique(&self.chemin, &texte, renommer).map_err(io)?;
        suivi.copie = false;
        for (d, x) in changees {
            suivi.non_lues.remove(d.cle.as_str());
            placer(&mut suivi.connues, &d.cle, x.clone());
        }
        Ok(sans_verrou)
    }
}

/// Un antivirus ou une sauvegarde peut tenir le fichier un court moment : le
/// renommage est réessayé pendant une seconde.
fn renommer(de: &Path, vers: &Path) -> io::Result<()> {
    for _ in 0..20 {
        if fs::rename(de, vers).is_ok() {
            return Ok(());
        }
        std::thread::sleep(PAUSE);
    }
    fs::rename(de, vers)
}

enum Verrou {
    Pris(fs::File),
    /// Une autre fenêtre le tient depuis trop longtemps.
    Occupe(PathBuf),
    /// Impossible à ouvrir ou à prendre : il ne protège que de deux fenêtres
    /// qui enregistrent en même temps, et ne doit pas empêcher d'enregistrer.
    Impossible(PathBuf, io::Error),
}

/// Un seul processus à la fois relit puis réécrit le fichier. Le verrou est sur
/// un fichier voisin (celui des préférences est remplacé à chaque écriture) et
/// tombe avec le processus.
fn verrouiller(chemin: &Path) -> Verrou {
    let nom = chemin.with_file_name(format!("{}.verrou", chemin.file_name().unwrap_or_default().to_string_lossy()));
    // en lecture seule (copie d'un autre PC, par exemple), il se prend aussi
    let ouvert = fs::File::options().create(true).write(true).truncate(false).open(&nom).or_else(|e| fs::File::open(&nom).map_err(|_| e));
    let verrou = match ouvert {
        Ok(f) => f,
        Err(e) => return Verrou::Impossible(nom, e),
    };
    for _ in 0..60 {
        match verrou.try_lock() {
            Ok(()) => return Verrou::Pris(verrou),
            Err(fs::TryLockError::WouldBlock) => std::thread::sleep(PAUSE),
            Err(fs::TryLockError::Error(e)) => return Verrou::Impossible(nom, e),
        }
    }
    Verrou::Occupe(nom)
}

/// Valeur à écrire quand une autre instance a changé la même clé entre-temps :
/// ses tableaux sont gardés, ceux de cette instance passent devant. Trop
/// d'entrées une fois réunies : la valeur de cette instance seule.
fn fusionner(d: &DefReglage, avant: Option<&Value>, apres: &Value, fichier: Option<&Value>) -> Value {
    let (Some(avant), Some(fichier)) = (avant, fichier) else { return apres.clone() };
    let fusion = match d.genre.as_str() {
        "compositions" => fusionner_objets(avant, apres, fichier, 1), // une composition ne se mélange pas
        "mots_voie" => fusionner_objets(avant, apres, fichier, 1),
        "obsoletes" => fusionner_objets(avant, apres, fichier, 3),
        "cles_ordre" => {
            let liste = |v: &Value| v.as_array().cloned().unwrap_or_default();
            let (avant, apres) = (liste(avant), liste(apres));
            let gardees = liste(fichier).into_iter().filter(|x| !avant.contains(x) || apres.contains(x)).collect::<Vec<_>>();
            let ajoutees = apres.into_iter().filter(|x| !avant.contains(x) && !gardees.contains(x)).collect::<Vec<_>>();
            Value::Array([gardees, ajoutees].concat())
        }
        _ => return apres.clone(),
    };
    valider_valeur(d, &fusion, &mut Vec::new()).unwrap_or_else(|| apres.clone())
}

fn fusionner_objets(avant: &Value, apres: &Value, fichier: &Value, profondeur: u8) -> Value {
    let (Some(a), Some(n), Some(f)) = (avant.as_object(), apres.as_object(), fichier.as_object()) else { return apres.clone() };
    let mut sortie = f.clone();
    for k in a.keys().chain(n.keys()).collect::<BTreeSet<_>>() {
        match (a.get(k), n.get(k)) {
            (x, y) if x == y => {}
            (_, None) => drop(sortie.remove(k)),
            (x, Some(y)) => {
                let z = match sortie.get(k) {
                    Some(present) if profondeur > 1 => fusionner_objets(x.unwrap_or(&json!({})), y, present, profondeur - 1),
                    _ => y.clone(),
                };
                sortie.insert(k.clone(), z);
            }
        }
    }
    Value::Object(sortie)
}

/// `renommer` remplacé dans les tests (panne simulée).
pub fn ecrire_texte_atomique(chemin: &Path, texte: &str, renommer: impl FnOnce(&Path, &Path) -> io::Result<()>) -> io::Result<()> {
    static COMPTEUR: AtomicU32 = AtomicU32::new(0);
    let dossier = chemin.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dossier)?;
    let n = COMPTEUR.fetch_add(1, Ordering::Relaxed);
    let tmp = dossier.join(format!(".preferences-{}-{n}.tmp", std::process::id()));
    let resultat = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(texte.as_bytes())?;
        f.sync_all()?;
        drop(f);
        renommer(&tmp, chemin)
    })();
    if resultat.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    resultat
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dossier(nom: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("flapflap-prefs-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// Une instance de l'application : lue une fois, puis enregistre tout l'état
    /// de son interface, comme `preferences.ts`.
    struct Instance {
        registre: Registre,
        prefs: Value,
    }

    impl Instance {
        fn ouvrir(f: &Path) -> Instance {
            let lu = charger(f, "h");
            Instance { registre: Registre::new(f.to_owned(), &lu), prefs: lu.preferences }
        }

        fn enregistrer(&self) -> Vec<Message> {
            self.registre.enregistrer(&self.prefs, "h2").unwrap()
        }

        fn changer(&mut self, cle: &str, valeur: Value) {
            placer(&mut self.prefs, cle, valeur);
            assert_eq!(self.enregistrer(), vec![], "{cle}");
        }

        /// La commande, puis l'interface qui retient le même choix.
        fn choisir(&mut self, cle: &str, choix: Value) {
            self.registre.choisir(cle, &ChoixPanneau::deserialize(&choix).unwrap(), "h2").unwrap();
            placer(&mut self.prefs, cle, choix);
        }
    }

    fn tableau(id: &str) -> Value {
        json!({ "id": id, "gare": "Valbourg", "voie": "1", "type": "P5(3)", "textes": true })
    }

    fn cle_ordre(id: &str) -> String {
        format!("{id}-0123456789abcdef")
    }

    #[test]
    fn cle_retiree_ignoree_sans_message() {
        let (v, m) = valider(&json!({ "schema_version": 1, "general": { "assistant_fait": true, "conditions_acceptees": 1 } }));
        assert_eq!(m, vec![]);
        assert_eq!(v["general"]["assistant_fait"], json!(true));
        assert!(v["general"].get("conditions_acceptees").is_none());
    }

    #[test]
    fn defauts_complets_et_valides() {
        let d = defauts();
        assert_eq!(d["schema_version"], 1);
        assert_eq!(obtenir(&d, "apparence.jeu_clair"), Some(&json!("windows-clair")));
        let (v, m) = valider(&d);
        assert_eq!(v, d);
        assert!(m.is_empty(), "{m:?}");
    }

    #[test]
    fn valeur_invalide_ignoree_seule_et_signalee() {
        let brut = json!({
            "schema_version": 1,
            "apparence": { "taille_texte": 300, "accent": "#ABCDEF", "densite": "compacte", "animations": "oui" },
            "inconnue": 3
        });
        let (v, m) = valider(&brut);
        assert_eq!(obtenir(&v, "apparence.taille_texte"), Some(&json!(100)));
        assert_eq!(obtenir(&v, "apparence.accent"), Some(&json!("#abcdef")));
        assert_eq!(obtenir(&v, "apparence.densite"), Some(&json!("compacte")));
        assert_eq!(obtenir(&v, "apparence.animations"), Some(&json!(true)));
        let cles: Vec<String> = m.iter().map(|x| format!("{} {x}", x.cle)).collect();
        assert_eq!(m.len(), 3, "{cles:?}");
        assert_eq!(m[0].to_string(), "« apparence.taille_texte » invalide (300) : valeur par défaut (100)");
        assert_eq!(m[2].cle, "preferences.inconnue");
    }

    #[test]
    fn jeux_personnalises_valides_un_par_un() {
        let mut bon = serde_json::to_value(apparence::jeu_fourni("dracula").unwrap()).unwrap();
        bon["id"] = json!("mon-jeu");
        bon["nom"] = json!("Mon jeu");
        let mut mauvais = bon.clone();
        mauvais["id"] = json!("autre");
        mauvais["couleurs"]["fond"] = json!("bleu");
        let double = bon.clone();
        let mut fourni = bon.clone();
        fourni["id"] = json!("dracula");
        let brut = json!({ "apparence": { "jeux_perso": [bon, mauvais, double, fourni], "jeu_sombre": "mon-jeu", "jeu_clair": "absent" } });
        let (v, m) = valider(&brut);
        let jeux = obtenir(&v, "apparence.jeux_perso").unwrap().as_array().unwrap();
        assert_eq!(jeux.len(), 1);
        assert_eq!(obtenir(&v, "apparence.jeu_sombre"), Some(&json!("mon-jeu")));
        assert_eq!(obtenir(&v, "apparence.jeu_clair"), Some(&json!("windows-clair")));
        let cles: Vec<&str> = m.iter().map(|x| x.cle.as_str()).collect();
        assert_eq!(cles, ["preferences.jeu_invalide", "preferences.jeu_double", "preferences.jeu_double", "preferences.jeu_absent"]);
    }

    #[test]
    fn fichier_absent_corrompu_ou_futur() {
        let d = dossier("charger");
        let f = d.join(FICHIER);
        let c = charger(&f, "20261116-120000");
        assert_eq!(c.preferences, defauts());
        assert!(c.messages.is_empty() && c.sauvegarde.is_none());

        fs::write(&f, "{ pas du json").unwrap();
        let c = charger(&f, "20261116-120000");
        assert_eq!(c.preferences, defauts());
        assert_eq!(c.messages[0].cle, "preferences.illisible");
        let s = c.sauvegarde.expect("sauvegarde");
        assert_eq!(fs::read_to_string(&s).unwrap(), "{ pas du json");
        assert!(s.ends_with("preferences.json.sauvegarde-20261116-120000"));

        fs::write(&f, r#"{ "schema_version": 99, "apparence": { "densite": "compacte" } }"#).unwrap();
        let c = charger(&f, "20261116-120001");
        assert_eq!(c.preferences, defauts());
        assert_eq!(c.messages[0].cle, "preferences.futur");
        assert!(c.sauvegarde.is_some());
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn aller_retour_ecriture_lecture_et_bom() {
        let d = dossier("ecrire");
        let f = d.join(FICHIER);
        let mut p = defauts();
        placer(&mut p, "apparence.accent", json!("systeme"));
        placer(&mut p, "apparence.taille_texte", json!(125));
        let lu = charger(&f, "x");
        assert!(Registre::new(f.clone(), &lu).enregistrer(&p, "x").unwrap().is_empty());
        assert_eq!(charger(&f, "x").preferences, p);
        let texte = fs::read_to_string(&f).unwrap();
        fs::write(&f, format!("\u{feff}{texte}")).unwrap();
        assert_eq!(charger(&f, "x").preferences, p);
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn ecriture_atomique_panne_au_renommage() {
        let d = dossier("panne");
        let f = d.join(FICHIER);
        fs::write(&f, "ancien").unwrap();
        let e = ecrire_texte_atomique(&f, "nouveau", |_, _| Err(io::Error::other("panne"))).unwrap_err();
        assert_eq!(e.to_string(), "panne");
        assert_eq!(fs::read_to_string(&f).unwrap(), "ancien");
        assert_eq!(fs::read_dir(&d).unwrap().count(), 1, "temporaire supprimé");
        fs::remove_dir_all(&d).ok();
    }

    /// Le fichier `.verrou` ne protège que de deux fenêtres à la fois : l'avoir
    /// en lecture seule, ou pas du tout, n'empêche pas d'enregistrer.
    #[test]
    fn verrou_abime_ou_pris() {
        let d = dossier("verrou");
        let f = d.join(FICHIER);
        let verrou = d.join(format!("{FICHIER}.verrou"));
        let mut a = Instance::ouvrir(&f);
        fs::write(&verrou, "").unwrap();
        let droits = |seule: bool| {
            let mut p = fs::metadata(&verrou).unwrap().permissions();
            p.set_readonly(seule);
            fs::set_permissions(&verrou, p).unwrap();
        };
        droits(true);
        a.changer("apparence.taille_texte", json!(110));
        // en lecture seule, il protège encore
        let autre = fs::File::open(&verrou).unwrap();
        autre.lock().unwrap();
        placer(&mut a.prefs, "apparence.taille_texte", json!(125));
        let e = a.registre.enregistrer(&a.prefs, "h").unwrap_err();
        assert_eq!(e.cle, "preferences.non_enregistrees");
        assert!(e.to_string().contains(&verrou.display().to_string()), "{e}");
        // rien de changé : ni attente, ni erreur
        placer(&mut a.prefs, "apparence.taille_texte", json!(110));
        a.enregistrer();
        drop(autre);
        droits(false);
        // impossible à créer : écrit quand même, dit une seule fois
        fs::remove_file(&verrou).unwrap();
        fs::create_dir(&verrou).unwrap();
        a.choisir("panneau.choisi", tableau("valbourg-1"));
        placer(&mut a.prefs, "apparence.taille_texte", json!(125));
        let dits: Vec<String> = a.enregistrer().into_iter().map(|m| m.cle).collect();
        assert_eq!(dits, ["preferences.sans_verrou"]);
        a.changer("apparence.taille_texte", json!(90));
        let lu = charger(&f, "h").preferences;
        assert_eq!((&lu["apparence"]["taille_texte"], &lu["panneau"]["choisi"]["id"]), (&json!(90), &json!("valbourg-1")));
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn migration_version_1_identite() {
        let (v, m) = migrer(json!({ "schema_version": 1 }), 1);
        assert_eq!(v, json!({ "schema_version": 1 }));
        assert!(m.is_empty());
    }

    /// Étapes injectées (une future version 2, puis 3) : appliquées dans
    /// l'ordre depuis la version du fichier, messages gardés.
    #[test]
    fn migration_par_etapes() {
        fn v1_v2(mut v: Value) -> (Value, Vec<Message>) {
            // renomme apparence.taille en apparence.taille_texte
            let t = v["apparence"].as_object_mut().and_then(|o| o.remove("taille")).unwrap_or(json!(100));
            v["apparence"]["taille_texte"] = t;
            v["schema_version"] = json!(2);
            (v, vec![msg!("preferences.inconnue", cle = "apparence.taille")])
        }
        fn v2_v3(mut v: Value) -> (Value, Vec<Message>) {
            v["schema_version"] = json!(3);
            (v, Vec::new())
        }
        let etapes: &[(u64, Etape)] = &[(2, v2_v3), (1, v1_v2)];
        let (v, m) = migrer_avec(json!({ "schema_version": 1, "apparence": { "taille": 125 } }), 1, etapes);
        assert_eq!(v, json!({ "schema_version": 3, "apparence": { "taille_texte": 125 } }));
        assert_eq!(m.len(), 1);
        // depuis la 2 : seule la seconde étape
        let (v, _) = migrer_avec(json!({ "schema_version": 2 }), 2, etapes);
        assert_eq!(v, json!({ "schema_version": 3 }));
    }

    /// Durée de l'affichage et veille : sans limite et bleu par défaut ; une
    /// valeur hors plage est refusée, pas arrondie.
    #[test]
    fn duree_de_l_affichage_et_veille() {
        let p = defauts();
        assert_eq!(obtenir(&p, "affichage.duree_min"), Some(&json!(0)));
        assert_eq!(obtenir(&p, "affichage.veille"), Some(&json!("bleu")));
        let lire = |cle: &str, v: Value| {
            let mut p = defauts();
            placer(&mut p, cle, v.clone());
            let (lues, messages) = valider(&p);
            (obtenir(&lues, cle) == Some(&v), messages.len())
        };
        for v in [json!(0), json!(1), json!(1440)] {
            assert_eq!(lire("affichage.duree_min", v.clone()), (true, 0), "{v}");
        }
        for v in [json!(-1), json!(1441), json!(7.5), json!("60"), json!(true), Value::Null] {
            assert_eq!(lire("affichage.duree_min", v.clone()), (false, 1), "{v}");
        }
        assert_eq!(lire("affichage.veille", json!("bini")), (true, 0));
        for v in [json!("BINI"), json!("rouge"), json!(1), Value::Null] {
            assert_eq!(lire("affichage.veille", v.clone()), (false, 1), "{v}");
        }
    }

    /// Export / import de tous les paramètres : aller-retour, refus motivés,
    /// tout ou rien.
    #[test]
    fn export_import_tout_ou_rien() {
        let mut p = defauts();
        placer(&mut p, "general.langue", json!("it"));
        placer(&mut p, "journal.lignes_max", json!(5000));
        let r = serde_json::to_value(crate::reglages::Reglages { adresse: 21, ..Default::default() }).unwrap();
        placer(&mut p, "disposition.fenetre", json!({ "x": 10, "y": 20, "largeur": 1200, "hauteur": 800, "agrandie": false }));
        let fichier = exporter(&p, &r);
        // la position de la fenêtre (état de ce PC) ne voyage pas
        assert!(obtenir(&fichier["preferences"], "disposition.fenetre").is_none());
        let (prefs, reglages) = valider_export(&fichier).expect("aller-retour");
        placer(&mut p, "disposition.fenetre", Value::Null);
        assert_eq!(prefs, p);
        assert_eq!(reglages.adresse, 21);

        let mut faux = fichier.clone();
        faux["preferences"]["journal"]["lignes_max"] = json!(50);
        faux["reglages"]["adresse"] = json!(999);
        let e = valider_export(&faux).unwrap_err();
        assert_eq!(e.len(), 2, "{e:?}");
        assert_eq!(e[0].cle, "preferences.invalide");
        assert_eq!(e[1].cle, "reglages.cle_invalide");

        let mut futur = fichier.clone();
        futur["version"] = json!(9);
        assert_eq!(valider_export(&futur).unwrap_err()[0].cle, "export.erreur.version_future");
        assert_eq!(valider_export(&json!({ "format": "autre" })).unwrap_err()[0].cle, "export.erreur.format");
        let mut schema = fichier;
        schema["preferences"]["schema_version"] = json!(7);
        assert_eq!(valider_export(&schema).unwrap_err()[0].cle, "preferences.erreur.version");
    }

    /// Tableau choisi, compositions et ordres confirmés : chaque défaut refuse
    /// la valeur, avec un message, jamais en silence.
    #[test]
    fn tableau_choisi_compositions_et_ordres() {
        let bon = json!({ "panneau": {
            "choisi": { "id": "valbourg-1", "gare": "Valbourg", "voie": null, "type": "P5(3)" },
            "compositions": { "valbourg-1": { "heure": 7, "via1": null, "destination": -1 } },
            "ordres_confirmes": [cle_ordre("valbourg-1"), cle_ordre("hautepierre-ouest")],
            "obsoletes_perso": { "sierre-voie-3": { "via2": { "0": true, "60": false } }, "valbourg-1": {} },
            "mots_voie": { "Biel/Bienne": "Gleis/Voie", "Valbourg": "" },
        }, "gare": { "bini_terminus": false } });
        let (v, m) = valider(&bon);
        assert_eq!(m, vec![]);
        for cle in ["panneau.choisi", "panneau.compositions", "panneau.ordres_confirmes", "panneau.obsoletes_perso", "panneau.mots_voie", "gare.bini_terminus"] {
            assert_eq!(obtenir(&v, cle), obtenir(&bon, cle), "{cle}");
        }
        let choisi = |id: &str, gare: &str, voie: Value, genre: &str| json!({ "id": id, "gare": gare, "voie": voie, "type": genre });
        let mauvais = [
            ("panneau.choisi", choisi("../x", "Valbourg", json!("1"), "P5(3)")),
            ("panneau.choisi", choisi("valbourg-1", " ", json!("1"), "P5(3)")),
            ("panneau.choisi", choisi("valbourg-1", &"V".repeat(61), json!("1"), "P5(3)")),
            ("panneau.choisi", choisi("valbourg-1", "Valbourg", json!(1), "P5(3)")),
            ("panneau.choisi", choisi("valbourg-1", "Valbourg", json!("1\n"), "P5(3)")),
            ("panneau.choisi", json!({ "id": "valbourg-1", "gare": "Valbourg", "type": "P5(3)" })),
            ("panneau.choisi", json!("valbourg-1")),
            ("panneau.compositions", json!({ "valbourg-1": { "heure": 62 } })),
            ("panneau.compositions", json!({ "valbourg-1": { "Heure": 1 } })),
            ("panneau.compositions", json!({ "Valbourg 1": { "heure": 1 } })),
            ("panneau.compositions", json!([1])),
            ("panneau.choisi", json!({ "id": "valbourg-1", "gare": "Valbourg", "voie": null, "type": "P5(3)", "textes": 1 })),
            ("panneau.choisi", choisi("com1", "Valbourg", json!("1"), "P5(3)")),
            ("panneau.ordres_confirmes", json!([cle_ordre("valbourg-1"), cle_ordre("valbourg-1")])),
            ("panneau.ordres_confirmes", json!([cle_ordre("valbourg-1"), 3])),
            ("panneau.ordres_confirmes", json!(["valbourg-1"])),
            ("panneau.ordres_confirmes", json!(["valbourg-1-0123456789ABCDEF"])),
            ("panneau.ordres_confirmes", json!(["../x-0123456789abcdef"])),
            ("panneau.obsoletes_perso", json!(["via2"])),
            ("panneau.obsoletes_perso", json!({ "../x": { "via2": { "3": true } } })),
            ("panneau.obsoletes_perso", json!({ "sierre-voie-3": { "Via 2": { "3": true } } })),
            ("panneau.obsoletes_perso", json!({ "sierre-voie-3": { "via2": [3] } })),
            ("panneau.obsoletes_perso", json!({ "sierre-voie-3": { "via2": { "3": null } } })),
            ("panneau.obsoletes_perso", json!({ "sierre-voie-3": { "via2": { "03": true } } })),
            ("panneau.obsoletes_perso", json!({ "sierre-voie-3": { "via2": { "-1": true } } })),
            ("panneau.obsoletes_perso", json!({ "sierre-voie-3": { "via2": { "61": true } } })),
            ("panneau.mots_voie", json!(["Voie"])),
            ("panneau.mots_voie", json!({ "Valbourg": "Quai" })),
            ("panneau.mots_voie", json!({ "Valbourg": null })),
            ("panneau.mots_voie", json!({ " ": "Voie" })),
            ("panneau.mots_voie", json!({ "V".repeat(61): "Voie" })),
            ("gare.bini_terminus", json!("oui")),
            ("disposition.palettes_obsoletes", json!("effacer")),
        ];
        for (cle, valeur) in mauvais {
            let mut brut = json!({ "panneau": {}, "gare": {}, "disposition": {} });
            placer(&mut brut, cle, valeur.clone());
            let (v, m) = valider(&brut);
            assert_eq!(m.len(), 1, "{cle} = {valeur} : {m:?}");
            assert_eq!((m[0].cle.as_str(), m[0].params.get("cle")), ("preferences.invalide", Some(&cle.into())));
            assert_eq!(obtenir(&v, cle), obtenir(&defauts(), cle));
        }
        // propres à ce PC : ni exportés, ni acceptés par un import ; le mot des plaques, lui, est un réglage
        let fichier = exporter(&v, &serde_json::to_value(crate::reglages::Reglages::default()).unwrap());
        assert_eq!(fichier["preferences"]["panneau"], json!({ "mots_voie": bon["panneau"]["mots_voie"] }));
        assert_eq!(fichier["preferences"]["gare"]["bini_terminus"], json!(false));
    }

    /// Choisi, enregistré, relu au démarrage suivant, réenregistré sans rien
    /// toucher : le tableau avec `textes` et la disposition acceptée restent
    /// valables, à la plus grande longueur permise.
    #[test]
    fn choix_et_accord_relus_au_demarrage_suivant() {
        let d = dossier("aller-retour");
        let f = d.join(FICHIER);
        let id = "v".repeat(crate::panneau::ID_MAX);
        let accords = json!([cle_ordre(&id), cle_ordre("valbourg-1")]);
        for textes in [true, false] {
            let mut choix = tableau(&id);
            choix["textes"] = textes.into();
            let mut a = Instance::ouvrir(&f);
            a.choisir("panneau.choisi", choix.clone());
            a.changer("panneau.ordres_confirmes", accords.clone());
            for _ in 0..2 {
                let lu = charger(&f, "x");
                assert!(lu.messages.is_empty() && lu.non_lues.is_empty(), "{:?}", lu.messages);
                assert_eq!(obtenir(&lu.preferences, "panneau.choisi"), Some(&choix));
                assert_eq!(obtenir(&lu.preferences, "panneau.ordres_confirmes"), Some(&accords));
                Instance::ouvrir(&f).changer("apparence.densite", json!("compacte"));
            }
        }
        fs::remove_dir_all(&d).ok();
    }

    /// Le vrai matériel et le simulateur, ouverts ensemble, fermés dans les deux
    /// ordres : chacun garde ce qu'il a changé, et rien de l'autre n'est perdu.
    #[test]
    fn deux_instances_dans_les_deux_ordres_de_fermeture() {
        for reel_dabord in [true, false] {
            let d = dossier(&format!("deux-{reel_dabord}"));
            let f = d.join(FICHIER);
            let mut avant = Instance::ouvrir(&f);
            avant.changer("panneau.compositions", json!({ "commun": { "heure": 1 }, "retire": { "heure": 2 } }));
            avant.changer("panneau.ordres_confirmes", json!([cle_ordre("commun"), cle_ordre("retire")]));
            avant.changer("panneau.obsoletes_perso", json!({ "commun": { "via1": { "1": true, "2": true } } }));

            let (mut reel, mut simulateur) = (Instance::ouvrir(&f), Instance::ouvrir(&f));
            reel.choisir("panneau.choisi", tableau("valbourg-1"));
            simulateur.choisir("panneau.choisi_simulateur", tableau("hautepierre-1"));
            reel.changer("panneau.ordres_confirmes", json!([cle_ordre("commun"), cle_ordre("valbourg-1")]));
            simulateur.changer("panneau.ordres_confirmes", json!([cle_ordre("commun"), cle_ordre("retire"), cle_ordre("hautepierre-1")]));
            reel.changer("panneau.obsoletes_perso", json!({ "commun": { "via1": { "1": true, "2": true, "3": true } }, "valbourg-1": { "via1": { "5": true } } }));
            simulateur.changer("panneau.obsoletes_perso", json!({ "commun": { "via1": { "1": true }, "via2": { "4": false } } }));
            reel.changer("panneau.compositions", json!({ "commun": { "heure": 7 }, "valbourg-1": { "heure": 8 } }));
            simulateur.changer("panneau.compositions", json!({ "commun": { "heure": 1 }, "retire": { "heure": 2 }, "hautepierre-1": { "heure": 9 } }));
            reel.changer("panneau.mots_voie", json!({ "Valbourg": "Gleis" }));
            simulateur.changer("panneau.mots_voie", json!({ "Hautepierre": "" }));
            reel.changer("apparence.densite", json!("compacte"));

            for i in if reel_dabord { [&reel, &simulateur] } else { [&simulateur, &reel] } {
                i.enregistrer(); // fermeture : tout l'état de l'interface
            }
            let lu = charger(&f, "x");
            assert!(lu.messages.is_empty() && lu.non_lues.is_empty(), "{:?}", lu.messages);
            let p = |cle: &str| obtenir(&lu.preferences, cle).unwrap().clone();
            assert_eq!(p("panneau.choisi"), tableau("valbourg-1"));
            assert_eq!(p("panneau.choisi_simulateur"), tableau("hautepierre-1"));
            assert_eq!(p("panneau.ordres_confirmes"), json!([cle_ordre("commun"), cle_ordre("valbourg-1"), cle_ordre("hautepierre-1")]));
            assert_eq!(
                p("panneau.obsoletes_perso"),
                json!({ "commun": { "via1": { "1": true, "3": true }, "via2": { "4": false } }, "valbourg-1": { "via1": { "5": true } } })
            );
            assert_eq!(p("panneau.compositions"), json!({ "commun": { "heure": 7 }, "valbourg-1": { "heure": 8 }, "hautepierre-1": { "heure": 9 } }));
            assert_eq!(p("panneau.mots_voie"), json!({ "Valbourg": "Gleis", "Hautepierre": "" }));
            assert_eq!(p("apparence.densite"), json!("compacte"));
            fs::remove_dir_all(&d).ok();
        }
    }

    /// Réunies, les entrées des deux instances dépassent le maximum : celles de
    /// l'instance qui écrit, jamais une valeur que la relecture refuserait.
    #[test]
    fn trop_d_entrees_une_fois_reunies() {
        let d = dossier("trop");
        let f = d.join(FICHIER);
        let max = definition("panneau.ordres_confirmes").unwrap().max.unwrap();
        let liste = |nom: &str| (0..max).map(|i| Value::from(cle_ordre(&format!("{nom}-{i}")))).collect::<Vec<_>>();
        let (mut a, mut b) = (Instance::ouvrir(&f), Instance::ouvrir(&f));
        a.changer("panneau.ordres_confirmes", liste("a").into());
        b.changer("panneau.ordres_confirmes", liste("b").into());
        let lu = charger(&f, "x");
        assert_eq!(lu.messages, vec![]);
        assert_eq!(obtenir(&lu.preferences, "panneau.ordres_confirmes"), Some(&liste("b").into()));
        fs::remove_dir_all(&d).ok();
    }

    /// Écritures en même temps dans deux fils : aucune ne se perd.
    #[test]
    fn ecritures_simultanees() {
        let d = dossier("simultanees");
        let f = d.join(FICHIER);
        let mut instances = [Instance::ouvrir(&f), Instance::ouvrir(&f)];
        std::thread::scope(|s| {
            for (n, i) in instances.iter_mut().enumerate() {
                s.spawn(move || {
                    let mut liste = Vec::new();
                    for k in 0..15 {
                        liste.push(Value::from(cle_ordre(&format!("t{n}-{k}"))));
                        i.changer("panneau.ordres_confirmes", liste.clone().into());
                    }
                });
            }
        });
        let lu = charger(&f, "x");
        assert_eq!(lu.messages, vec![]);
        assert_eq!(obtenir(&lu.preferences, "panneau.ordres_confirmes").unwrap().as_array().unwrap().len(), 30);
        fs::remove_dir_all(&d).ok();
    }

    /// Une valeur abîmée, une clé inconnue ou une valeur refusée par le Rust ne
    /// change rien d'autre, et n'est remplacée que par un choix.
    #[test]
    fn valeur_abimee_gardee_jusqu_a_un_choix() {
        let d = dossier("abimee");
        let f = d.join(FICHIER);
        let brut = |f: &Path| serde_json::from_str::<Value>(&fs::read_to_string(f).unwrap()).unwrap();
        let ancien = json!({ "schema_version": 1, "apparence": { "taille_texte": 300 }, "futur": { "x": 1 }, "panneau": { "choisi": { "id": "../x" }, "choisi_simulateur": tableau("valbourg-1") } });
        fs::write(&f, ancien.to_string()).unwrap();
        let mut a = Instance::ouvrir(&f);
        assert_eq!(charger(&f, "x").non_lues, NonLues::from(["apparence.taille_texte", "panneau.choisi"]));
        a.enregistrer();
        assert_eq!(brut(&f), ancien, "rien de changé : rien d'écrit");
        a.changer("apparence.densite", json!("compacte"));
        let mut attendu = ancien.clone();
        placer(&mut attendu, "apparence.densite", json!("compacte"));
        assert_eq!(brut(&f), attendu);

        // un tableau dans l'état de l'interface n'est pas un choix : ni Sierre par
        // défaut, ni « à choisir », ni un autre
        for x in [json!({ "id": ID_A_CHOISIR, "gare": "?", "voie": null, "type": "?" }), defauts()["panneau"]["choisi"].clone(), tableau("autre-1")] {
            a.changer("panneau.choisi", x);
            assert_eq!(brut(&f), attendu);
        }
        // valeur refusée, ou absente de l'envoi : la clé du fichier reste
        placer(&mut a.prefs, "panneau.choisi_simulateur", json!({ "id": 3 }));
        assert_eq!(a.enregistrer().len(), 1);
        a.prefs["panneau"].as_object_mut().unwrap().remove("choisi_simulateur");
        assert_eq!(a.enregistrer(), vec![]);
        assert_eq!(brut(&f), attendu);
        for refusee in [json!("énorme"), Value::Null] {
            placer(&mut a.prefs, "apparence.densite", refusee);
            assert_eq!(a.enregistrer().len(), 1);
            assert_eq!(brut(&f), attendu, "ni la valeur refusée, ni son défaut");
        }
        placer(&mut a.prefs, "apparence.densite", json!("compacte"));
        // un vrai choix la remplace
        a.choisir("panneau.choisi", tableau("hautepierre-1"));
        assert_eq!(charger(&f, "x").non_lues, NonLues::from(["apparence.taille_texte"]));
        assert_eq!(brut(&f)["panneau"], json!({ "choisi": tableau("hautepierre-1"), "choisi_simulateur": tableau("valbourg-1") }));

        // section entière perdue : refaite sans que l'absence du choix dise Sierre
        fs::write(&f, r#"{"schema_version":1,"panneau":3}"#).unwrap();
        let mut a = Instance::ouvrir(&f);
        a.changer("panneau.ordres_confirmes", json!([cle_ordre("valbourg-1")]));
        for cle in ["choisi", "choisi_simulateur"] {
            assert_eq!(brut(&f)["panneau"][cle]["id"], json!(ID_A_CHOISIR), "{cle}");
        }
        fs::remove_dir_all(&d).ok();
    }

    /// Fichier abîmé ou effacé pendant que l'application tourne : ce qu'elle
    /// avait lu y revient, et l'original refusé est copié.
    #[test]
    fn fichier_perdu_en_cours_de_route() {
        let d = dossier("route");
        let f = d.join(FICHIER);
        let mut a = Instance::ouvrir(&f);
        a.choisir("panneau.choisi", tableau("valbourg-1"));
        let copie = d.join(format!("{FICHIER}.sauvegarde-h2"));
        for perdu in ["{ \"schema_ver", "effacé"] {
            fs::remove_file(&copie).ok();
            if perdu == "effacé" {
                fs::remove_file(&f).unwrap();
            } else {
                fs::write(&f, perdu).unwrap();
            }
            let densite = if perdu == "effacé" { "normale" } else { "compacte" };
            a.changer("apparence.densite", json!(densite));
            let lu = charger(&f, "x");
            assert!(lu.messages.is_empty() && lu.non_lues.is_empty(), "{:?}", lu.messages);
            assert_eq!(lu.preferences, a.prefs);
            assert_eq!(fs::read_to_string(&copie).ok().as_deref(), (perdu != "effacé").then_some(perdu));
        }
        // copie impossible (un dossier porte son nom) : le fichier n'est pas touché
        fs::remove_file(&copie).ok();
        fs::create_dir(&copie).unwrap();
        fs::write(&f, "{").unwrap();
        placer(&mut a.prefs, "apparence.densite", json!("compacte"));
        let e = a.registre.enregistrer(&a.prefs, "h2").unwrap_err();
        assert_eq!(e.cle, "preferences.non_enregistrees");
        assert_eq!(fs::read_to_string(&f).unwrap(), "{");
        // choix que la relecture refuserait : refusé tout de suite
        let mut long = tableau("valbourg-1");
        long["voie"] = json!("v".repeat(VOIE_MAX + 1));
        assert_eq!(a.registre.choisir("panneau.choisi", &ChoixPanneau::deserialize(&long).unwrap(), "h2").unwrap_err().cle, "preferences.non_enregistrees");
        fs::remove_dir_all(&d).ok();
    }

    /// `preferences.json` écrit par la 0.7.0, toutes ses clés changées : rien
    /// n'est perdu, et le tableau de départ est Sierre voie 3.
    #[test]
    fn fichier_de_la_0_7_0_relu_sans_perte() {
        let d = dossier("0.7.0");
        let f = d.join(FICHIER);
        let mut jeu = serde_json::to_value(apparence::jeu_fourni("dracula").unwrap()).unwrap();
        (jeu["id"], jeu["nom"]) = (json!("mon-jeu"), json!("Mon jeu"));
        let ancien = json!({
            "schema_version": 1,
            "general": { "langue": "it", "assistant_fait": true },
            "avance": { "mode_developpeur": true },
            "mises_a_jour": { "au_demarrage": false, "choix_fait": true },
            "apparence": {
                "jeu_clair": "mon-jeu", "jeu_sombre": "dracula", "accent": "#abcdef", "accent_barre_titre": true, "densite": "compacte",
                "jeux_perso": [jeu], "taille_texte": 125, "animations": false, "contraste_bordures": true
            },
            "disposition": { "details_techniques": true, "fenetre": { "x": 10, "y": 20, "largeur": 1200, "hauteur": 800, "agrandie": false } },
            "journal": { "detail_octets": true, "lignes_max": 5000 }
        });
        fs::write(&f, serde_json::to_string_pretty(&ancien).unwrap()).unwrap();
        let c = charger(&f, "x");
        assert!(c.messages.is_empty() && c.sauvegarde.is_none(), "{:?}", c.messages);
        let mut verifiees = 0;
        for d in definitions() {
            match obtenir(&ancien, &d.cle) {
                Some(v) => {
                    assert_eq!(obtenir(&c.preferences, &d.cle), Some(v), "{}", d.cle);
                    assert_ne!(*v, d.defaut, "{} : la valeur d'essai doit différer du défaut", d.cle);
                    verifiees += 1;
                }
                None => assert_eq!(obtenir(&c.preferences, &d.cle), Some(&d.defaut), "{}", d.cle),
            }
        }
        assert_eq!(verifiees, 18, "toutes les clés de la 0.7.0");
        assert_eq!(obtenir(&c.preferences, "panneau.choisi").unwrap()["id"], json!(crate::panneau::SIERRE));
        // réécrit puis relu : identique
        let registre = Registre::new(f.clone(), &c);
        assert!(registre.enregistrer(&c.preferences, "x").unwrap().is_empty());
        assert_eq!(charger(&f, "x").preferences, c.preferences);
        let mut changees = c.preferences.clone();
        placer(&mut changees, "panneau.choisi", tableau("valbourg-1"));
        registre.choisir("panneau.choisi", &ChoixPanneau::deserialize(tableau("valbourg-1")).unwrap(), "x").unwrap();
        assert_eq!((charger(&f, "x").preferences, registre.connues()), (changees.clone(), changees));
        fs::remove_dir_all(&d).ok();
    }

    /// Fichier écrit par le lot 3 (langue, mode développeur, apparence) :
    /// relu sans un seul message.
    #[test]
    fn fichier_du_lot_3_relu_sans_message() {
        let d = dossier("lot3");
        let f = d.join(FICHIER);
        fs::write(
            &f,
            r#"{ "schema_version": 1, "general": { "langue": "de" }, "avance": { "mode_developpeur": true },
                 "apparence": { "jeu_clair": "dracula", "taille_texte": 125, "densite": "compacte" } }"#,
        )
        .unwrap();
        let c = charger(&f, "x");
        assert!(c.messages.is_empty(), "{:?}", c.messages);
        assert_eq!(obtenir(&c.preferences, "general.langue"), Some(&json!("de")));
        assert_eq!(obtenir(&c.preferences, "journal.lignes_max"), Some(&json!(20000)));
        fs::remove_dir_all(&d).ok();
    }
}
