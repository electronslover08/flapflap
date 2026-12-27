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

use crate::apparence::{self, est_hex, est_id};
use crate::message::Message;
use crate::msg;
use crate::panneau::{est_cle_module, est_id_panneau, MODULES_MAX};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::OnceLock;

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
        // tableau choisi : { id, gare, voie | null, type }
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
            Some(json!({ "id": id, "gare": gare, "voie": voie, "type": genre }))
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
        "identifiants" => {
            let liste = v.as_array().filter(|l| d.max.is_none_or(|m| l.len() as i64 <= m))?;
            let mut vus = BTreeSet::new();
            liste.iter().all(|x| x.as_str().is_some_and(|id| est_id_panneau(id) && vus.insert(id))).then(|| v.clone())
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

/// Préférences lues -> (préférences complètes et valides, messages).
pub fn valider(brut: &Value) -> (Value, Vec<Message>) {
    let mut messages = Vec::new();
    if !brut.is_object() {
        return (defauts(), vec![msg!("preferences.erreur.objet")]);
    }
    let mut v = defauts();
    for d in definitions() {
        let Some(x) = obtenir(brut, &d.cle) else { continue };
        match valider_valeur(d, x, &mut messages) {
            Some(ok) => placer(&mut v, &d.cle, ok),
            None => messages.push(msg!("preferences.invalide", cle = &d.cle, valeur = court(x), defaut = court(&d.defaut))),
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
        }
    }
    let mut autres = Vec::new();
    inconnues(brut, "", &mut autres);
    for cle in autres {
        messages.push(msg!("preferences.inconnue", cle = cle));
    }
    (v, messages)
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
    let mise_de_cote = |futur: bool, detail: Message| {
        let sauvegarde = sauvegarder(chemin, horodatage);
        let s = sauvegarde.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
        let m = if futur {
            msg!("preferences.futur", detail = detail, sauvegarde = s)
        } else {
            msg!("preferences.illisible", detail = detail, sauvegarde = s)
        };
        Chargement { preferences: defauts(), messages: vec![m], sauvegarde }
    };
    let octets = match fs::read(chemin) {
        Ok(o) => o,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Chargement { preferences: defauts(), messages: vec![], sauvegarde: None },
        Err(e) => {
            return Chargement {
                preferences: defauts(),
                messages: vec![msg!("preferences.illisible", detail = e.to_string(), sauvegarde = "")],
                sauvegarde: None,
            }
        }
    };
    let octets = octets.strip_prefix(b"\xEF\xBB\xBF".as_slice()).unwrap_or(&octets);
    let brut = match std::str::from_utf8(octets).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<Value>(t).map_err(|e| e.to_string())) {
        Ok(v) if v.is_object() => v,
        Ok(_) => return mise_de_cote(false, msg!("preferences.erreur.objet")),
        Err(e) => return mise_de_cote(false, msg!("preferences.erreur.json", erreur = e)),
    };
    let version_fichier = brut.get("schema_version").and_then(Value::as_u64).unwrap_or(1);
    if version_fichier > version() {
        return mise_de_cote(true, msg!("preferences.erreur.version", version = version_fichier as i64, connue = version() as i64));
    }
    let (brut, mut messages) = migrer(brut, version_fichier);
    let (preferences, autres) = valider(&brut);
    messages.extend(autres);
    Chargement { preferences, messages, sauvegarde: None }
}

/// Écriture atomique : fichier temporaire dans le même dossier, synchronisé,
/// puis renommé. Les préférences sont validées d'abord : seules des valeurs
/// valides sont écrites.
pub fn ecrire(chemin: &Path, preferences: &Value) -> io::Result<Vec<Message>> {
    let (v, messages) = valider(preferences);
    ecrire_texte_atomique(chemin, &serde_json::to_string_pretty(&v).map_err(io::Error::other)?, |t, d| fs::rename(t, d))?;
    Ok(messages)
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
        assert!(ecrire(&f, &p).unwrap().is_empty());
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
            "ordres_confirmes": ["valbourg-1", "hautepierre-ouest"],
            "obsoletes_perso": { "sierre-voie-3": { "via2": { "0": true, "60": false } }, "valbourg-1": {} },
        }, "gare": { "bini_terminus": false } });
        let (v, m) = valider(&bon);
        assert_eq!(m, vec![]);
        for cle in ["panneau.choisi", "panneau.compositions", "panneau.ordres_confirmes", "panneau.obsoletes_perso", "gare.bini_terminus"] {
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
            ("panneau.ordres_confirmes", json!(["valbourg-1", "valbourg-1"])),
            ("panneau.ordres_confirmes", json!(["valbourg-1", 3])),
            ("panneau.obsoletes_perso", json!(["via2"])),
            ("panneau.obsoletes_perso", json!({ "../x": { "via2": { "3": true } } })),
            ("panneau.obsoletes_perso", json!({ "sierre-voie-3": { "Via 2": { "3": true } } })),
            ("panneau.obsoletes_perso", json!({ "sierre-voie-3": { "via2": [3] } })),
            ("panneau.obsoletes_perso", json!({ "sierre-voie-3": { "via2": { "3": null } } })),
            ("panneau.obsoletes_perso", json!({ "sierre-voie-3": { "via2": { "03": true } } })),
            ("panneau.obsoletes_perso", json!({ "sierre-voie-3": { "via2": { "-1": true } } })),
            ("panneau.obsoletes_perso", json!({ "sierre-voie-3": { "via2": { "61": true } } })),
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
        // propres à ce PC : ni exportés, ni acceptés par un import
        let fichier = exporter(&v, &serde_json::to_value(crate::reglages::Reglages::default()).unwrap());
        assert_eq!(fichier["preferences"]["panneau"], json!({}));
        assert_eq!(fichier["preferences"]["gare"]["bini_terminus"], json!(false));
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
        assert!(ecrire(&f, &c.preferences).unwrap().is_empty());
        assert_eq!(charger(&f, "x").preferences, c.preferences);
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
