//! Le tableau courant : modules, ordre du message, palettes, BINI.
//!
//! Trois origines :
//! - **Sierre, voie 3**, intégré : modules et palettes de `flapflap.json`
//!   (généré depuis Python) et complément `tables/panneaux/sierre-voie-3.json` ;
//! - **importé** : un fichier JSON par tableau, lu dans le dossier
//!   `panneaux` de l'utilisateur et validé ([`Panneau::lire`]) ;
//! - **générique** : gare et type de `gares.json`, disposition de
//!   `types_panneaux.json`, sans aucun texte de palette.
//!
//! Une palette obsolète reste utilisable partout ; seul `bini` la refuse.
//! L'identité « Sierre » vient de [`Panneau::est_sierre`], jamais d'un nom de
//! fichier : elle décide des écritures dans les modules.

use crate::apparence::est_hex;
use crate::cotapi::{self, message_affichage};
use crate::json_strict;
use crate::message::{liste, Message, Param, POINT_VIRGULE, VIRGULE};
use crate::msg;
use crate::preferences::{ecrire_texte_atomique, texte_court, GARE_MAX, TYPE_MAX, VOIE_MAX};
use crate::tables::{tables, Palette, POSITION_ABSENTE};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// Identifiant du tableau intégré, réservé.
pub const SIERRE: &str = "sierre-voie-3";
/// Version du format d'un fichier de tableau.
pub const SCHEMA: u64 = 1;
/// Le plus grand type connu a 23 modules.
pub const MODULES_MAX: usize = 40;
pub const ID_MAX: usize = 60;
/// Taille maximale d'un fichier (un tableau complet pèse environ 110 Ko).
pub const TAILLE_MAX: u64 = 2 * 1024 * 1024;
/// Raisons citées pour un fichier refusé ; les autres sont comptées.
const RAISONS_MAX: usize = 20;
/// Écrit à la place d'un choix qui n'a pas pu être lu : aucun tableau ne peut
/// porter cet identifiant, le démarrage suivant reste donc bloqué.
pub const ID_A_CHOISIR: &str = "choix-a-refaire";
const VOIES_MAX: usize = 60;
const TEXTE_MAX: usize = 200;
/// Cotes par défaut d'un module (mm).
const HAUTEUR_MM: u32 = 140;
const PAS_LIGNE_MM: u32 = 157;
const COTE_MAX: u64 = 10_000;
/// Bleu d'une palette au neutre, et blanc de son texte.
const FOND_NEUTRE: &str = "#2d327d";
const TEXTE_NEUTRE: &str = "#ffffff";
/// Au-delà de cette largeur, un module répond un type « large ».
const LARGE_MM: u32 = 180;

/// `[a-z0-9-]` : sert aussi de nom de fichier, ne sort donc pas du dossier et
/// n'est pas un périphérique de Windows (« com1.json » peut ouvrir le port).
pub fn est_id_panneau(id: &str) -> bool {
    (1..=ID_MAX).contains(&id.len())
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !est_nom_de_windows(id)
}

fn est_nom_de_windows(id: &str) -> bool {
    matches!(id, "con" | "prn" | "aux" | "nul")
        || ["com", "lpt"].iter().any(|p| id.strip_prefix(p).is_some_and(|n| n.len() == 1 && ("1"..="9").contains(&n)))
}

/// Chiffres hexadécimaux de l'empreinte d'une disposition.
const EMPREINTE: usize = 16;

/// `<identifiant>-<empreinte>` : voir [`Panneau::cle_ordre`].
pub fn est_cle_ordre(cle: &str) -> bool {
    cle.rsplit_once('-').is_some_and(|(id, empreinte)| {
        est_id_panneau(id) && empreinte.len() == EMPREINTE && empreinte.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

pub fn est_cle_module(cle: &str) -> bool {
    (1..=30).contains(&cle.len()) && cle.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EtatPanneau {
    /// Réservé au tableau intégré.
    Essaye,
    ControleSurDocument,
    NonControle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fonction {
    Heure,
    Minute,
    Retard,
    Categorie,
    Via,
    Remarque,
    Destination,
    /// Rôle inconnu (panneau sans textes).
    Autre,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModulePanneau {
    /// Unique dans le tableau ; Sierre garde ses 8 clés.
    pub cle: String,
    pub fonction: Fonction,
    /// À partir de 1 ; ne sert que si la fonction se répète.
    pub numero: u8,
    pub nom: Message,
    pub ligne: u8,
    pub x_mm: u32,
    pub y_mm: u32,
    pub largeur_mm: u32,
    pub hauteur_mm: u32,
    /// 40 ou 62 ; la table de codes en découle.
    pub positions: usize,
    /// Place dans le message (0 = premier code).
    pub rang: usize,
    /// Palettes imprimées connues (vide : textes inconnus).
    pub palettes: BTreeMap<usize, Palette>,
    /// Textes complets des palettes non vides : zone gauche, texte et cartouche
    /// réunis ([`Palette::texte_complet`]).
    pub textes: BTreeMap<usize, String>,
    /// État effectif, choix de l'utilisateur compris. Information, jamais un
    /// filtre : une palette obsolète s'envoie.
    pub obsoletes: BTreeSet<usize>,
    /// Palettes que l'utilisateur a changées : rendue obsolète (vrai) ou valable
    /// (faux). Toujours le contraire de l'état d'origine.
    pub obsoletes_perso: BTreeMap<usize, bool>,
    /// Palette générale d'une famille de trains (« RE »), déclarée par le fichier
    /// quand son texte ne suffit pas à la reconnaître. Module de catégorie seul.
    pub familles: BTreeMap<String, usize>,
}

/// Choix de l'utilisateur dans un tableau : module, position, obsolète ou non.
pub type ObsoletesPerso = BTreeMap<String, BTreeMap<usize, bool>>;

impl ModulePanneau {
    /// Position bleue : toujours la dernière, celle que commande l'espace.
    pub fn neutre(&self) -> usize {
        self.positions - 1
    }

    /// Texte complet imprimé (None : palette vide, neutre ou texte inconnu).
    pub fn texte(&self, position: usize) -> Option<&str> {
        self.textes.get(&position).map(String::as_str)
    }

    pub fn est_obsolete(&self, position: usize) -> bool {
        self.obsoletes.contains(&position)
    }

    /// `None` : état d'origine. Un choix égal à l'état d'origine n'est pas gardé.
    fn definir_obsolete(&mut self, position: usize, obsolete: Option<bool>) {
        let origine = self.obsoletes_perso.get(&position).map_or(self.est_obsolete(position), |choix| !choix);
        let voulu = obsolete.unwrap_or(origine);
        if voulu {
            self.obsoletes.insert(position);
        } else {
            self.obsoletes.remove(&position);
        }
        if voulu == origine {
            self.obsoletes_perso.remove(&position);
        } else {
            self.obsoletes_perso.insert(position, voulu);
        }
    }

    /// Position dont le texte vérifie `accepte` : la première valable, sinon la
    /// première obsolète.
    pub fn chercher(&self, accepte: impl Fn(&str) -> bool) -> Option<usize> {
        let trouvees: Vec<usize> = self.textes.iter().filter(|(_, t)| accepte(t)).map(|(&p, _)| p).collect();
        trouvees.iter().copied().find(|&p| !self.est_obsolete(p)).or(trouvees.first().copied())
    }

    /// Position au texte exact (aucun texte approchant).
    pub fn position_du_texte(&self, texte: &str) -> Option<usize> {
        self.chercher(|t| t == texte)
    }

    /// Position d'un nombre imprimé : « 14. », « 05 », « 5 ».
    fn position_du_nombre(&self, n: u8) -> Option<usize> {
        self.chercher(|t| t.trim().trim_end_matches('.').parse() == Ok(n))
    }

    /// Type que répondrait un module simulé : 01 ou 02, plus 40 si large.
    pub fn type_simule(&self) -> u8 {
        let simple = if self.positions == 40 { 0x01 } else { 0x02 };
        if self.largeur_mm > LARGE_MM {
            simple | crate::modules_cotapi::TYPE_LARGE
        } else {
            simple
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaletteVisee {
    pub module: String,
    pub position: usize,
}

/// Bande fixe de la façade, sans module.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaceVide {
    pub ligne: u8,
    pub x_mm: u32,
    pub largeur_mm: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Panneau {
    pub id: String,
    pub gare: String,
    /// Numéro de la gare dans l'horaire en ligne (None : absente ou inconnue).
    pub id_api: Option<u32>,
    pub type_panneau: String,
    /// Voies équipées de ce tableau (None : inconnues).
    pub voies: Option<Vec<String>>,
    /// Voie choisie.
    pub voie: Option<String>,
    /// Mot de la plaque de voie (« Voie », « Gleis ») : celui de la gare, jamais
    /// traduit. None : pas connu, la plaque reste sans mot.
    pub mot_voie: Option<String>,
    pub variante: Option<String>,
    /// Triés par rang.
    pub modules: Vec<ModulePanneau>,
    /// Vide : pas de BINI sur ce tableau.
    pub bini: Vec<PaletteVisee>,
    /// Palettes qui annoncent un train supprimé, de la meilleure à la moins
    /// bonne, déclarées par le fichier (vide : cherchées par leur texte).
    pub suppression: Vec<PaletteVisee>,
    pub ordre_prouve: bool,
    pub etat: EtatPanneau,
    pub sans_plaque: bool,
    pub places_vides: Vec<PlaceVide>,
}

// ------------------------------------------------------------ données publiques

#[derive(Debug, Deserialize)]
struct ModuleType {
    fonction: Fonction,
    ligne: u8,
    x_mm: u32,
    y_mm: u32,
    largeur_mm: u32,
    hauteur_mm: u32,
    positions: usize,
}

/// Pourquoi un type n'est pas pris en charge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Raison {
    HeureSeule,
    PetitesPalettes,
    Lettres,
    LettresSecteurs,
    SansDessin,
}

impl Raison {
    fn message(self) -> Message {
        match self {
            Raison::HeureSeule => msg!("panneau.raison.heure_seule"),
            Raison::PetitesPalettes => msg!("panneau.raison.petites_palettes"),
            Raison::Lettres => msg!("panneau.raison.lettres"),
            Raison::LettresSecteurs => msg!("panneau.raison.lettres_secteurs"),
            Raison::SansDessin => msg!("panneau.raison.sans_dessin"),
        }
    }
}

#[derive(Debug, Deserialize)]
struct Dessin {
    ordre_prouve: bool,
    sans_plaque: bool,
    modules: Vec<ModuleType>,
    places_vides: Vec<PlaceVide>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum TypePanneau {
    Refuse { raison: Raison },
    Dessin(Dessin),
}

fn types() -> &'static BTreeMap<String, TypePanneau> {
    #[derive(Deserialize)]
    struct Fichier {
        types: BTreeMap<String, TypePanneau>,
    }
    static T: OnceLock<BTreeMap<String, TypePanneau>> = OnceLock::new();
    T.get_or_init(|| {
        let f: Fichier = serde_json::from_str(include_str!("../../../tables/types_panneaux.json")).expect("types_panneaux.json illisible");
        f.types
    })
}

fn dessin(type_panneau: &str) -> Result<&'static Dessin, Message> {
    match types().get(type_panneau) {
        Some(TypePanneau::Dessin(d)) => Ok(d),
        Some(TypePanneau::Refuse { raison }) => Err(msg!("panneau.non_pris_en_charge", raison = raison.message())),
        None => Err(msg!("panneau.erreur.type", type_panneau = type_panneau)),
    }
}

#[derive(Debug, Deserialize)]
struct PanneauGare {
    id: String,
    #[serde(rename = "type")]
    type_panneau: String,
    voies: Option<Vec<String>>,
    /// Partie de la gare, quand les voies ne sont pas connues.
    #[serde(default)]
    lieu: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Gare {
    gare: String,
    id_api: Option<u32>,
    panneaux: Vec<PanneauGare>,
    remarque: Option<String>,
    /// Mot de la plaque de voie : « Gleis » dans les gares alémaniques, « Voie »
    /// dans les gares romandes. Absent là où il n'est pas confirmé.
    #[serde(default)]
    mot_voie: Option<String>,
}

fn gares() -> &'static [Gare] {
    #[derive(Deserialize)]
    struct Fichier {
        gares: Vec<Gare>,
    }
    static G: OnceLock<Vec<Gare>> = OnceLock::new();
    G.get_or_init(|| {
        let f: Fichier = serde_json::from_str(include_str!("../../../tables/gares.json")).expect("gares.json illisible");
        f.gares
    })
}

fn mot_voie(gare: &str) -> Option<String> {
    gares().iter().find(|g| g.gare == gare)?.mot_voie.clone()
}

// ------------------------------------------------------------ construction

fn nom_module(f: Fonction, n: u8, libelle: Option<&str>, repetee: bool) -> Message {
    if let Some(l) = libelle {
        return msg!("brut", texte = l);
    }
    match (f, repetee) {
        (Fonction::Heure, false) => msg!("module.heure"),
        (Fonction::Heure, true) => msg!("module.heure_n", n = n),
        (Fonction::Minute, false) => msg!("module.minute"),
        (Fonction::Minute, true) => msg!("module.minute_n", n = n),
        (Fonction::Retard, false) => msg!("module.retard"),
        (Fonction::Retard, true) => msg!("module.retard_n", n = n),
        (Fonction::Categorie, false) => msg!("module.categorie"),
        (Fonction::Categorie, true) => msg!("module.categorie_n", n = n),
        (Fonction::Remarque, false) => msg!("module.remarque"),
        (Fonction::Remarque, true) => msg!("module.remarque_n", n = n),
        (Fonction::Destination, false) => msg!("module.destination"),
        (Fonction::Destination, true) => msg!("module.destination_n", n = n),
        (Fonction::Via, _) => msg!("module.via", n = n),
        (Fonction::Autre, _) => msg!("module.autre", n = n),
    }
}

fn cle_fonction(f: Fonction) -> &'static str {
    match f {
        Fonction::Heure => "heure",
        Fonction::Minute => "minute",
        Fonction::Retard => "retard",
        Fonction::Categorie => "categorie",
        Fonction::Via => "via",
        Fonction::Remarque => "remarque",
        Fonction::Destination => "destination",
        Fonction::Autre => "autre",
    }
}

/// `bini` : palettes imprimées, valables, une par module.
fn valider_bini(bini: &[PaletteVisee], modules: &[ModulePanneau], erreurs: &mut Vec<Message>) {
    let mut vus = BTreeSet::new();
    for v in bini {
        let Some(m) = modules.iter().find(|m| m.cle == v.module) else {
            erreurs.push(msg!("panneau.erreur.bini_absente", module = &v.module, position = v.position));
            continue;
        };
        if m.texte(v.position).is_none() {
            erreurs.push(msg!("panneau.erreur.bini_absente", module = &v.module, position = v.position));
        } else if m.est_obsolete(v.position) {
            erreurs.push(msg!("panneau.erreur.bini_obsolete", position = v.position, module = &v.module));
        }
        if !vus.insert(&v.module) {
            erreurs.push(msg!("panneau.erreur.bini_double", module = &v.module));
        }
    }
}

/// Palette désignée par un champ du fichier : imprimée, obsolète permise.
fn valider_palette(champ: &str, m: Option<&ModulePanneau>, v: &PaletteVisee, erreurs: &mut Vec<Message>) {
    if m.and_then(|m| m.texte(v.position)).is_none() {
        erreurs.push(msg!("panneau.erreur.palette_designee", champ = champ, module = &v.module, position = v.position));
    }
}

/// Champs d'un objet JSON ; chaque manque ou type faux ajoute une raison.
struct Lecteur<'a> {
    objet: &'a Map<String, Value>,
    /// Module en cours, devant le nom du champ dans les messages.
    prefixe: String,
    erreurs: Vec<Message>,
}

impl<'a> Lecteur<'a> {
    fn refuser(&mut self, champ: &str) {
        self.erreurs.push(msg!("panneau.erreur.champ", champ = format!("{}{champ}", self.prefixe)));
    }

    fn lire<T>(&mut self, champ: &str, f: impl FnOnce(&'a Value) -> Option<T>) -> Option<T> {
        let lu = self.objet.get(champ).and_then(f);
        if lu.is_none() {
            self.refuser(champ);
        }
        lu
    }

    /// Champ qui peut manquer ou valoir null ; présent, il doit être valable.
    fn facultatif<T>(&mut self, champ: &str, f: impl FnOnce(&'a Value) -> Option<T>) -> Option<T> {
        match self.objet.get(champ) {
            None | Some(Value::Null) => None,
            Some(_) => self.lire(champ, f),
        }
    }
}

fn texte_de(v: &Value, max: usize) -> Option<String> {
    v.as_str().filter(|t| texte_court(t, max)).map(str::to_owned)
}

fn entier(v: &Value, max: u64) -> Option<u64> {
    v.as_u64().filter(|&n| n <= max)
}

fn cote(v: &Value) -> Option<u32> {
    entier(v, COTE_MAX).map(|n| n as u32)
}

fn lire_palette(v: &Value) -> Result<Palette, &'static str> {
    let o = v.as_object().ok_or("palettes")?;
    let texte = o.get("texte").and_then(Value::as_str).filter(|t| t.chars().count() <= TEXTE_MAX && !t.chars().any(char::is_control));
    let couleur = |cle: &'static str| o.get(cle).and_then(Value::as_str).filter(|c| est_hex(c)).map(str::to_owned).ok_or(cle);
    let drapeau = |cle: &'static str| o.get(cle).and_then(Value::as_bool).ok_or(cle);
    let zone = |cle: &'static str| match o.get(cle) {
        None | Some(Value::Null) => Ok(None),
        Some(z) => texte_de(z, TEXTE_MAX).map(Some).ok_or(cle),
    };
    let couleur_zone = |cle: &'static str| match o.get(cle) {
        None | Some(Value::Null) => Ok(None),
        Some(_) => couleur(cle).map(Some),
    };
    Ok(Palette {
        texte: texte.ok_or("texte")?.to_owned(),
        fond: couleur("fond")?,
        couleur_texte: couleur("couleur_texte")?,
        italique: drapeau("italique")?,
        oeil: drapeau("oeil")?,
        zone_gauche: zone("zone_gauche")?,
        cartouche: zone("cartouche")?,
        zone_gauche_fond: couleur_zone("zone_gauche_fond")?,
        zone_gauche_texte: couleur_zone("zone_gauche_texte")?,
    })
}

struct ModuleLu {
    module: ModulePanneau,
    libelle: Option<String>,
    y_donne: bool,
}

/// Un module d'un fichier ; None si un champ de base manque.
fn lire_module(v: &Value, indice: usize, erreurs: &mut Vec<Message>) -> Option<ModuleLu> {
    let prefixe = format!("modules[{indice}].");
    let Some(objet) = v.as_object() else {
        erreurs.push(msg!("panneau.erreur.champ", champ = format!("modules[{indice}]")));
        return None;
    };
    let mut l = Lecteur { objet, prefixe, erreurs: Vec::new() };
    let cle = l.lire("cle", |v| v.as_str().map(str::to_owned));
    if let Some(c) = cle.as_deref().filter(|c| !est_cle_module(c)) {
        l.erreurs.push(msg!("panneau.erreur.cle", module = c.chars().take(40).collect::<String>()));
    }
    let fonction = l.lire("fonction", |v| Fonction::deserialize(v).ok());
    let numero = l.facultatif("numero", |v| entier(v, 99).filter(|&n| n >= 1)).unwrap_or(1) as u8;
    let libelle = l.facultatif("libelle", |v| texte_de(v, GARE_MAX));
    let ligne = l.lire("ligne", |v| entier(v, 19)).map(|n| n as u8);
    let x_mm = l.lire("x_mm", cote);
    let y_mm = l.facultatif("y_mm", cote);
    let largeur_mm = l.lire("largeur_mm", |v| cote(v).filter(|&n| n > 0));
    let hauteur_mm = l.facultatif("hauteur_mm", |v| cote(v).filter(|&n| n > 0));
    let positions = l.lire("positions", Value::as_u64);
    let table = l.lire("table", |v| v.as_str());
    let rang = l.lire("rang", |v| entier(v, 1000)).map(|n| n as usize);
    let neutre = l.lire("neutre", Value::as_u64);
    let palettes = l.lire("palettes", Value::as_object);
    let obsoletes = l.lire("obsoletes", Value::as_array);
    let familles = l.facultatif("familles", |v| {
        let f = BTreeMap::<String, usize>::deserialize(v).ok()?;
        // ailleurs que dans une catégorie, personne ne la lirait : une erreur du fichier
        (f.is_empty() || fonction == Some(Fonction::Categorie)).then_some(f)
    });
    erreurs.append(&mut l.erreurs);
    let (cle, positions) = (cle?, positions?);
    if positions != 40 && positions != 62 {
        erreurs.push(msg!("panneau.erreur.positions", module = &cle, positions = positions.to_string()));
        return None;
    }
    if let Some(t) = table.filter(|t| *t != positions.to_string()) {
        let t: String = t.chars().take(10).collect();
        erreurs.push(msg!("panneau.erreur.table", module = &cle, table = t, positions = positions.to_string()));
    }
    let dernier = positions - 1;
    if let Some(n) = neutre.filter(|&n| n != dernier) {
        erreurs.push(msg!("panneau.erreur.neutre", module = &cle, neutre = n.to_string(), attendu = dernier.to_string()));
    }
    let hors_plage = |p: String| msg!("panneau.erreur.position", module = &cle, position = p, max = (dernier - 1).to_string());
    let mut lues = BTreeMap::new();
    for (k, v) in palettes? {
        // « 07 » refusé : deux clés pourraient viser la même palette
        let Some(p) = k.parse::<u64>().ok().filter(|p| p.to_string() == *k && *p <= dernier) else {
            erreurs.push(hors_plage(k.chars().take(10).collect()));
            continue;
        };
        match lire_palette(v) {
            // le neutre est bleu et vide : imprimé, « Mettre sur bleu » l'afficherait
            Ok(palette) if p == dernier && !palette.texte_complet().is_empty() => erreurs.push(hors_plage(p.to_string())),
            Ok(_) if p == dernier => {}
            Ok(palette) => {
                lues.insert(p as usize, palette);
            }
            Err(champ) => erreurs.push(msg!("panneau.erreur.palette", module = &cle, position = p.to_string(), champ = champ)),
        }
    }
    let mut anciennes = BTreeSet::new();
    for v in obsoletes? {
        match entier(v, dernier - 1) {
            Some(p) => {
                anciennes.insert(p as usize);
            }
            None => erreurs.push(hors_plage(v.to_string().chars().take(10).collect())),
        }
    }
    let fonction = fonction?;
    let ligne = ligne?;
    let module = ModulePanneau {
        nom: msg!("brut", texte = &cle), // remplacé quand tous les modules sont lus
        cle,
        fonction,
        numero,
        ligne,
        x_mm: x_mm?,
        y_mm: y_mm.unwrap_or(u32::from(ligne) * PAS_LIGNE_MM),
        largeur_mm: largeur_mm?,
        hauteur_mm: hauteur_mm.unwrap_or(HAUTEUR_MM),
        positions: positions as usize,
        rang: rang?,
        textes: lues.iter().map(|(&p, x)| (p, x.texte_complet())).filter(|(_, t)| !t.is_empty()).collect(),
        palettes: lues,
        obsoletes: anciennes,
        obsoletes_perso: BTreeMap::new(),
        familles: familles.unwrap_or_default(),
    };
    for (famille, &position) in &module.familles {
        let visee = PaletteVisee { module: module.cle.clone(), position };
        valider_palette(&format!("familles.{famille}"), Some(&module), &visee, erreurs);
    }
    Some(ModuleLu { module, libelle, y_donne: y_mm.is_some() })
}

/// Clés uniques, rangs de 0 à n - 1.
fn verifier_places(modules: &[ModuleLu], erreurs: &mut Vec<Message>) {
    let mut cles = BTreeSet::new();
    for m in modules {
        if !cles.insert(&m.module.cle) {
            erreurs.push(msg!("panneau.erreur.cle_double", module = &m.module.cle));
        }
    }
    if !modules.iter().enumerate().all(|(i, m)| m.module.rang == i) {
        let rangs = liste(modules.iter().map(|m| m.module.rang.to_string()), VIRGULE);
        erreurs.push(msg!("panneau.erreur.rangs", rangs = rangs, dernier = modules.len().saturating_sub(1)));
    }
}

impl Panneau {
    /// Tableau intégré. Une erreur ne peut venir que d'un fichier versionné
    /// faux, contrôlé par les tests : d'où la panique, comme `tables()`.
    pub fn sierre() -> &'static Arc<Panneau> {
        #[derive(Deserialize)]
        struct Complement {
            id: String,
            gare: String,
            id_api: u32,
            #[serde(rename = "type")]
            type_panneau: String,
            voies: Vec<String>,
            etat: EtatPanneau,
            ordre_prouve: bool,
            bini: Vec<PaletteVisee>,
        }
        static S: OnceLock<Arc<Panneau>> = OnceLock::new();
        S.get_or_init(|| {
            let c: Complement =
                serde_json::from_str(include_str!("../../../tables/panneaux/sierre-voie-3.json")).expect("sierre-voie-3.json illisible");
            assert_eq!(c.id, SIERRE);
            let t = tables();
            let modules: Vec<ModulePanneau> = t
                .champs
                .iter()
                .enumerate()
                .map(|(rang, champ)| {
                    let (ligne, x_mm, largeur_mm) = t.disposition.modules[&champ.cle];
                    let (fonction, numero) = match champ.cle.as_str() {
                        "heure" => (Fonction::Heure, 1),
                        "minute" => (Fonction::Minute, 1),
                        "retard" => (Fonction::Retard, 1),
                        "categorie" => (Fonction::Categorie, 1),
                        "via1" => (Fonction::Via, 1),
                        "remarque" => (Fonction::Remarque, 1),
                        "via2" => (Fonction::Via, 2),
                        "destination" => (Fonction::Destination, 1),
                        autre => panic!("tables : module « {autre} » inconnu"),
                    };
                    // texte de la table (journal), dessin de la palette
                    let palettes = champ
                        .positions_avec_texte()
                        .map(|(p, texte)| (p, Palette { texte: texte.to_owned(), ..t.palettes[&champ.cle][p].clone() }))
                        .collect();
                    ModulePanneau {
                        cle: champ.cle.clone(),
                        fonction,
                        numero,
                        nom: champ.nom(),
                        ligne,
                        x_mm,
                        y_mm: u32::from(ligne) * (t.disposition.haut_module_mm + t.disposition.ecart_mm),
                        largeur_mm,
                        hauteur_mm: t.disposition.haut_module_mm,
                        positions: champ.positions,
                        rang,
                        // la table donne déjà le texte complet (« R Regio »)
                        textes: champ.positions_avec_texte().map(|(p, t)| (p, t.to_owned())).collect(),
                        palettes,
                        obsoletes: champ.obsoletes.clone(),
                        obsoletes_perso: BTreeMap::new(),
                        familles: BTreeMap::new(),
                    }
                })
                .collect();
            let mut erreurs = Vec::new();
            valider_bini(&c.bini, &modules, &mut erreurs);
            assert!(erreurs.is_empty(), "sierre-voie-3.json : {erreurs:?}");
            let (debut, fin) = t.disposition.cache_ligne1;
            Arc::new(Panneau {
                id: c.id,
                gare: c.gare,
                id_api: Some(c.id_api),
                type_panneau: c.type_panneau,
                voie: c.voies.first().cloned(),
                mot_voie: Some(t.disposition.mot_voie.clone()),
                voies: Some(c.voies),
                variante: None,
                modules,
                bini: c.bini,
                suppression: Vec::new(),
                ordre_prouve: c.ordre_prouve,
                etat: c.etat,
                sans_plaque: false,
                places_vides: vec![PlaceVide { ligne: 0, x_mm: debut, largeur_mm: fin - debut }],
            })
        })
    }

    /// Lit un tableau importé. Rien n'est corrigé en silence : chaque défaut est
    /// une raison de refus. Seule exception : « essaye », réservé au tableau
    /// intégré, devient « non contrôlé ». Les champs inconnus (`source`…) sont
    /// ignorés, donc jamais montrés ni exportés.
    pub fn lire(v: &Value) -> Result<Panneau, Vec<Message>> {
        let Some(objet) = v.as_object() else { return Err(vec![msg!("panneau.erreur.contenu")]) };
        let mut l = Lecteur { objet, prefixe: String::new(), erreurs: Vec::new() };
        match l.lire("schema", Value::as_u64) {
            Some(SCHEMA) => {}
            Some(n) => return Err(vec![msg!("panneau.erreur.schema", recu = n.to_string(), connu = SCHEMA.to_string())]),
            None => return Err(l.erreurs),
        }
        let id = l.lire("id", |v| v.as_str().map(str::to_owned));
        match id.as_deref() {
            Some(i) if i == SIERRE || i == ID_A_CHOISIR || est_nom_de_windows(i) => l.erreurs.push(msg!("panneau.erreur.reserve", id = i)),
            Some(i) if !est_id_panneau(i) => {
                l.erreurs.push(msg!("panneau.erreur.identifiant", id = i.chars().take(ID_MAX).collect::<String>(), max = ID_MAX));
            }
            _ => {}
        }
        let gare = l.lire("gare", |v| texte_de(v, GARE_MAX));
        let id_api = l.facultatif("id_api", |v| v.as_u64().and_then(|n| u32::try_from(n).ok()));
        let type_panneau = l.lire("type", |v| texte_de(v, TYPE_MAX));
        let dessin = type_panneau.as_deref().and_then(|t| match dessin(t) {
            Ok(d) => Some(d),
            Err(_) => {
                l.erreurs.push(msg!("panneau.erreur.type", type_panneau = t));
                None
            }
        });
        // null = voies inconnues, mais la clé doit être là
        let voies = l.lire("voies", |v| match v {
            Value::Null => Some(None),
            Value::Array(a) if (1..=VOIES_MAX).contains(&a.len()) => {
                let textes: Vec<String> = a.iter().map(|x| texte_de(x, VOIE_MAX)).collect::<Option<_>>()?;
                let uniques: BTreeSet<&String> = textes.iter().collect();
                (uniques.len() == textes.len()).then_some(Some(textes))
            }
            _ => None,
        });
        let variante = l.facultatif("variante", |v| texte_de(v, GARE_MAX));
        let etat = l.lire("etat", |v| EtatPanneau::deserialize(v).ok());
        let ordre_prouve = l.lire("ordre_prouve", Value::as_bool);
        let r4 = l.facultatif("r4_attendu", |v| texte_de(v, MODULES_MAX));
        let sans_plaque = l.facultatif("sans_plaque", Value::as_bool);
        let bini = l.lire("bini", |v| Vec::<PaletteVisee>::deserialize(v).ok());
        let suppression = l.facultatif("suppression", |v| Vec::<PaletteVisee>::deserialize(v).ok()).unwrap_or_default();
        let bruts = l.lire("modules", Value::as_array);
        let mut erreurs = l.erreurs;

        let mut lus: Vec<ModuleLu> = Vec::new();
        if let Some(bruts) = bruts {
            if !(1..=MODULES_MAX).contains(&bruts.len()) {
                erreurs.push(msg!("panneau.erreur.modules", nombre = bruts.len(), max = MODULES_MAX));
                return Err(erreurs);
            }
            lus = bruts.iter().enumerate().filter_map(|(i, m)| lire_module(m, i, &mut erreurs)).collect();
            if lus.len() == bruts.len() {
                lus.sort_by_key(|m| m.module.rang);
                verifier_places(&lus, &mut erreurs);
            }
        }
        // hauteur sur la façade : celle du type, si le module est à sa place
        if let Some(d) = dessin {
            for (m, t) in lus.iter_mut().zip(&d.modules).filter(|(m, _)| !m.y_donne) {
                if (m.module.ligne, m.module.largeur_mm) == (t.ligne, t.largeur_mm) {
                    m.module.y_mm = t.y_mm;
                }
            }
        }
        let mut nombres: BTreeMap<Fonction, usize> = BTreeMap::new();
        for m in &lus {
            *nombres.entry(m.module.fonction).or_default() += 1;
        }
        let modules: Vec<ModulePanneau> = lus
            .into_iter()
            .map(|ModuleLu { mut module, libelle, .. }| {
                module.nom = nom_module(module.fonction, module.numero, libelle.as_deref(), nombres[&module.fonction] > 1);
                module
            })
            .collect();
        let bini = bini.unwrap_or_default();
        if erreurs.is_empty() {
            valider_bini(&bini, &modules, &mut erreurs);
            for v in &suppression {
                valider_palette("suppression", modules.iter().find(|m| m.cle == v.module), v, &mut erreurs);
            }
        }
        let (Some(id), Some(gare), Some(type_panneau), Some(voies), Some(etat), Some(ordre_prouve), Some(dessin)) =
            (id, gare, type_panneau, voies, etat, ordre_prouve, dessin)
        else {
            return Err(erreurs);
        };
        let p = Panneau {
            id,
            mot_voie: mot_voie(&gare),
            gare,
            id_api,
            type_panneau,
            voies,
            voie: None,
            variante,
            modules,
            bini,
            suppression,
            ordre_prouve,
            etat: if etat == EtatPanneau::Essaye { EtatPanneau::NonControle } else { etat },
            sans_plaque: sans_plaque.unwrap_or(dessin.sans_plaque),
            places_vides: dessin.places_vides.clone(),
        };
        if let Some(r4) = r4.filter(|r| erreurs.is_empty() && *r != p.r4_attendu()) {
            erreurs.push(msg!("panneau.erreur.r4", r4 = r4, attendu = p.r4_attendu()));
        }
        if erreurs.is_empty() {
            Ok(p)
        } else {
            Err(erreurs)
        }
    }

    /// Contenu d'un fichier (BOM accepté).
    pub fn lire_octets(octets: &[u8]) -> Result<Panneau, Vec<Message>> {
        let v = json_strict::lire(octets).map_err(|e| vec![msg!("theme.erreur.json", erreur = e.to_string())])?;
        Panneau::lire(&v)
    }

    /// Tableau sans textes, d'après la liste publique des gares et des types.
    pub fn generique(type_panneau: &str, gare: &str, voie: Option<&str>) -> Result<Panneau, Message> {
        let g = gares().iter().find(|g| g.gare == gare).ok_or_else(|| msg!("panneau.gare_inconnue", gare = gare))?;
        let absente = || msg!("panneau.voie_absente", gare = gare, type_panneau = type_panneau, voie = voie.unwrap_or("?"));
        let p = g.panneaux.iter().find(|p| p.type_panneau == type_panneau).ok_or_else(absente)?;
        let d = dessin(type_panneau)?;
        let mut numeros: BTreeMap<Fonction, u8> = BTreeMap::new();
        let mut modules: Vec<ModulePanneau> = d
            .modules
            .iter()
            .enumerate()
            .map(|(rang, m)| {
                let n = numeros.entry(m.fonction).or_default();
                *n += 1;
                let base = cle_fonction(m.fonction);
                ModulePanneau {
                    cle: if *n == 1 && m.fonction != Fonction::Autre { base.to_owned() } else { format!("{base}{n}") },
                    fonction: m.fonction,
                    numero: *n,
                    nom: msg!("brut", texte = base), // remplacé ci-dessous
                    ligne: m.ligne,
                    x_mm: m.x_mm,
                    y_mm: m.y_mm,
                    largeur_mm: m.largeur_mm,
                    hauteur_mm: m.hauteur_mm,
                    positions: m.positions,
                    rang,
                    palettes: BTreeMap::new(),
                    textes: BTreeMap::new(),
                    obsoletes: BTreeSet::new(),
                    obsoletes_perso: BTreeMap::new(),
                    familles: BTreeMap::new(),
                }
            })
            .collect();
        for m in &mut modules {
            m.nom = nom_module(m.fonction, m.numero, None, numeros[&m.fonction] > 1);
        }
        Panneau {
            id: p.id.clone(),
            gare: g.gare.clone(),
            id_api: g.id_api,
            type_panneau: p.type_panneau.clone(),
            voies: p.voies.clone(),
            voie: None,
            mot_voie: g.mot_voie.clone(),
            variante: None,
            modules,
            bini: Vec::new(),
            suppression: Vec::new(),
            ordre_prouve: d.ordre_prouve,
            etat: EtatPanneau::NonControle,
            sans_plaque: d.sans_plaque,
            places_vides: d.places_vides.clone(),
        }
        .avec_voie(voie)
    }

    /// Le même tableau, sur une voie donnée. Voies connues : `voie` doit en
    /// faire partie ; sans choix, la seule voie est prise.
    pub fn avec_voie(mut self, voie: Option<&str>) -> Result<Panneau, Message> {
        self.voie = match (&self.voies, voie) {
            (Some(connues), Some(v)) if !connues.iter().any(|c| c == v) => {
                return Err(msg!("panneau.voie_absente", gare = &self.gare, type_panneau = &self.type_panneau, voie = v));
            }
            (Some(connues), None) if connues.len() == 1 => Some(connues[0].clone()),
            (_, v) => v.map(str::to_owned),
        };
        Ok(self)
    }

    /// Le tableau intégré, seul dont les modules peuvent être programmés. Un
    /// fichier importé ne peut pas porter cet identifiant.
    pub fn est_sierre(&self) -> bool {
        self.id == SIERRE
    }

    /// Une seule face, constatée sur place. Les autres tableaux en ont peut-être
    /// deux : leurs relectures sont montrées en entier.
    pub fn une_face(&self) -> bool {
        self.est_sierre()
    }

    pub fn module(&self, cle: &str) -> Option<&ModulePanneau> {
        self.modules.iter().find(|m| m.cle == cle)
    }

    /// Au moins un texte de palette connu.
    pub fn textes_connus(&self) -> bool {
        self.modules.iter().any(|m| !m.palettes.is_empty())
    }

    /// L'ordre des modules et le nombre de palettes sont sûrs. Sans textes, ce
    /// nombre vient du type seul : il est supposé.
    pub fn ordre_sur(&self) -> bool {
        self.ordre_prouve && self.textes_connus()
    }

    /// Ce que l'utilisateur accepte quand l'ordre n'est pas sûr : l'identifiant
    /// et l'empreinte de la disposition (modules dans l'ordre du message, place
    /// sur la façade, nombre de palettes). Un réimport qui la change demande un
    /// nouvel accord ; des textes corrigés, non.
    pub fn cle_ordre(&self) -> String {
        // FNV-1a : la valeur est enregistrée, elle ne doit dépendre ni de la
        // version de Rust ni du PC
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for m in &self.modules {
            let avant = self.modules.iter().filter(|x| (x.ligne, x.x_mm) < (m.ligne, m.x_mm)).count();
            let trait_du_module = format!("{},{},{},{},{avant},{};", m.cle, cle_fonction(m.fonction), m.numero, m.ligne, m.positions);
            for b in trait_du_module.bytes() {
                h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
            }
        }
        format!("{}-{h:016x}", self.id)
    }

    /// « Sierre/Siders, voie 3 », ou la gare seule.
    pub fn nom(&self) -> Message {
        match &self.voie {
            Some(v) => msg!("panneau.nom", gare = &self.gare, voie = v),
            None => msg!("brut", texte = &self.gare),
        }
    }

    // -------------------------------------------------------- protocole
    /// Codes d'une face, dans l'ordre du message.
    pub fn codes_face(&self, positions: &[i32]) -> Result<String, Message> {
        if positions.len() != self.modules.len() {
            return Err(msg!(
                "cotapi.positions_attendues",
                attendues = self.modules.len().to_string(),
                recues = positions.len().to_string(),
            ));
        }
        self.modules.iter().zip(positions).map(|(m, &p)| cotapi::code_palette(m.positions, p)).collect()
    }

    pub fn message(&self, adresse: u8, positions: &[i32]) -> Result<Vec<u8>, Message> {
        message_affichage(adresse, &[&self.codes_face(positions)?])
    }

    /// Tous les modules au bleu.
    pub fn neutres(&self) -> Vec<i32> {
        self.modules.iter().map(|m| m.neutre() as i32).collect()
    }

    // ------------------------------------------------- palettes obsolètes
    /// Rend une palette obsolète (`Some(true)`), valable (`Some(false)`) ou à son
    /// état d'origine (`None`). Refus : module inconnu, position absente ou bleue.
    pub fn definir_obsolete(&mut self, module: &str, position: usize, obsolete: Option<bool>) -> Result<(), Message> {
        match self.modules.iter_mut().find(|m| m.cle == module && position < m.neutre()) {
            Some(m) => {
                m.definir_obsolete(position, obsolete);
                Ok(())
            }
            None => Err(msg!("panneau.obsolete_inconnue", gare = &self.gare, position = position, module = module)),
        }
    }

    /// Toutes les palettes à leur état d'origine.
    pub fn retablir_obsoletes(&mut self) {
        for m in &mut self.modules {
            for position in std::mem::take(&mut m.obsoletes_perso).into_keys() {
                if !m.obsoletes.remove(&position) {
                    m.obsoletes.insert(position);
                }
            }
        }
    }

    /// Applique les choix enregistrés. Rend une raison pour chaque choix ignoré :
    /// un catalogue réimporté n'a pas forcément les mêmes modules.
    pub fn appliquer_obsoletes(&mut self, choix: &ObsoletesPerso) -> Vec<Message> {
        self.retablir_obsoletes();
        let choix = choix.iter().flat_map(|(module, palettes)| palettes.iter().map(move |(&p, &o)| (module, p, o)));
        choix.filter_map(|(module, p, o)| self.definir_obsolete(module, p, Some(o)).err()).collect()
    }

    /// Choix de l'utilisateur, seulement les modules qui en ont.
    pub fn obsoletes_perso(&self) -> ObsoletesPerso {
        let changes = self.modules.iter().filter(|m| !m.obsoletes_perso.is_empty());
        changes.map(|m| (m.cle.clone(), m.obsoletes_perso.clone())).collect()
    }

    /// Palettes de BINI rendues obsolètes : un fichier ne peut pas en donner
    /// (`valider_bini`), c'est donc un choix de l'utilisateur.
    pub fn bini_obsolete(&self) -> Option<Message> {
        let obsoletes = self.bini.iter().filter_map(|v| {
            let m = self.module(&v.module).filter(|m| m.est_obsolete(v.position))?;
            Some(self.texte_position(m.rang, v.position as i32))
        });
        let textes: Vec<Param> = obsoletes.collect();
        (!textes.is_empty()).then(|| msg!("affichage.bini_obsolete", textes = liste(textes, VIRGULE)))
    }

    /// BINI : les palettes de `bini`, tout le reste au bleu. Strict : aucune ne
    /// doit être obsolète.
    pub fn positions_bini(&self) -> Option<Vec<i32>> {
        if self.raison_bini().is_some() {
            return None;
        }
        let mut positions = self.neutres();
        for v in &self.bini {
            let m = self.module(&v.module)?;
            positions[m.rang] = v.position as i32;
        }
        Some(positions)
    }

    /// Pourquoi BINI est impossible (None : possible).
    pub fn raison_bini(&self) -> Option<Message> {
        if !self.bini.is_empty() {
            self.bini_obsolete()
        } else if self.textes_connus() {
            Some(msg!("affichage.bini_absent"))
        } else {
            Some(msg!("affichage.bini_sans_textes"))
        }
    }

    /// Codes R2 -> position de chaque module (None : code inconnu, ou ligne
    /// d'une autre longueur).
    pub fn positions_depuis_codes(&self, ligne: &str) -> Option<Vec<Option<i32>>> {
        if ligne.chars().count() != self.modules.len() {
            return None;
        }
        Some(
            self.modules
                .iter()
                .zip(ligne.chars())
                .map(|(m, code)| cotapi::position_depuis_code(m.positions, code).map(|p| p as i32))
                .collect(),
        )
    }

    /// Configuration R4 attendue : 4 = 40 palettes, 6 = 62.
    pub fn r4_attendu(&self) -> String {
        self.modules.iter().map(|m| if m.positions == 40 { '4' } else { '6' }).collect()
    }

    /// Lignes d'une relecture R1-R4 qui parlent de modules réels. À Sierre, la
    /// première seulement : le contrôleur est resté réglé pour deux faces, la
    /// deuxième ligne décrit 8 modules qui n'existent pas.
    pub fn lignes_relues(&self, rep: &str, question: &str) -> Vec<String> {
        let mut lignes = cotapi::lignes_readback_de(self.modules.len(), rep, question);
        if self.une_face() {
            lignes.truncate(1);
        }
        lignes
    }

    pub fn formater_reponses(&self, questions: &[String], reponses: &[String]) -> Vec<Message> {
        cotapi::formater_reponses_de(self, questions, reponses)
    }

    /// Texte d'une position, comme dans le journal : celui de la palette (jamais
    /// traduit), « (neutre) », « (palette vide) », ou « n° 20 » si le texte
    /// n'est pas connu.
    pub fn texte_position(&self, rang: usize, position: i32) -> Param {
        if position == POSITION_ABSENTE {
            return msg!("cotapi.module_absent").into();
        }
        let Some((m, p)) = self.modules.get(rang).zip(usize::try_from(position).ok()) else {
            return msg!("palette.numero", n = position).into();
        };
        if p == m.neutre() {
            return msg!("cotapi.neutre").into();
        }
        match m.texte(p) {
            Some(t) => t.into(),
            None if self.est_sierre() || m.palettes.contains_key(&p) => msg!("cotapi.palette_vide").into(),
            None => msg!("palette.numero", n = p).into(),
        }
    }

    /// Textes des modules qui ne sont pas au bleu, dans l'ordre du message.
    pub fn textes(&self, positions: &[i32]) -> Param {
        let visibles = self.modules.iter().zip(positions).filter(|(m, &p)| p != m.neutre() as i32);
        liste(visibles.map(|(m, &p)| self.texte_position(m.rang, p)), VIRGULE)
    }

    // -------------------------------------------------------- recherche
    /// Palette de l'heure, cherchée dans les textes du premier module d'heure.
    pub fn position_heure(&self, heure: u8) -> Option<usize> {
        self.modules.iter().find(|m| m.fonction == Fonction::Heure)?.position_du_nombre(heure)
    }

    pub fn position_minute(&self, minute: u8) -> Option<usize> {
        self.modules.iter().find(|m| m.fonction == Fonction::Minute)?.position_du_nombre(minute)
    }
}

// ------------------------------------------------------------ choix et liste

/// Tableau choisi, tel qu'il est enregistré (`panneau.choisi`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChoixPanneau {
    pub id: String,
    pub gare: String,
    pub voie: Option<String>,
    #[serde(rename = "type")]
    pub type_panneau: String,
    /// [`ResumePanneau::textes`] au moment du choix.
    #[serde(default)]
    pub textes: bool,
}

/// Le tableau d'un choix : intégré, importé, sinon générique. Un choix qui ne
/// correspond plus à rien est une erreur, jamais un retour à Sierre ; un tableau
/// choisi avec ses textes ne devient jamais son homonyme sans textes, dont le
/// nombre de palettes peut différer.
pub fn resoudre(choix: &ChoixPanneau, importes: &[Arc<Panneau>]) -> Result<Arc<Panneau>, Message> {
    if choix.id == SIERRE {
        return Ok(Arc::clone(Panneau::sierre()));
    }
    let importe = importes.iter().find(|p| p.id == choix.id);
    if choix.textes && !importe.is_some_and(|p| p.textes_connus()) {
        return Err(msg!("panneau.introuvable", id = &choix.id));
    }
    if let Some(p) = importe {
        return Panneau::clone(p).avec_voie(choix.voie.as_deref()).map(Arc::new);
    }
    let connu = gares().iter().any(|g| g.gare == choix.gare && g.panneaux.iter().any(|p| p.id == choix.id && p.type_panneau == choix.type_panneau));
    if !connu {
        return Err(msg!("panneau.introuvable", id = &choix.id));
    }
    Panneau::generique(&choix.type_panneau, &choix.gare, choix.voie.as_deref()).map(Arc::new)
}

/// Le tableau d'un choix, en ne lisant que son fichier dans le dossier des
/// tableaux importés.
pub fn charger(dossier: &Path, choix: &ChoixPanneau) -> Result<Arc<Panneau>, Message> {
    let mut importes = Vec::new();
    if choix.id != SIERRE && est_id_panneau(&choix.id) {
        let chemin = dossier.join(format!("{}.json", choix.id));
        let present = chemin.try_exists().map_err(|e| refus(&chemin, vec![msg!("theme.erreur.fichier", erreur = e.to_string())]))?;
        if present {
            importes.push(lire_nomme(&chemin)?);
        }
    }
    resoudre(choix, &importes)
}

/// Une ligne de la liste des tableaux.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ResumePanneau {
    pub id: String,
    pub gare: String,
    #[serde(rename = "type")]
    pub type_panneau: String,
    pub voies: Option<Vec<String>>,
    pub variante: Option<String>,
    pub etat: EtatPanneau,
    pub textes: bool,
    pub bini: bool,
    pub id_api: Option<u32>,
    /// Partie de la gare, et remarque de la liste publique (français).
    pub lieu: Option<String>,
    pub remarque: Option<String>,
    /// Type non pris en charge : la raison (None : peut se choisir).
    pub refus: Option<Message>,
}

impl ResumePanneau {
    fn de(p: &Panneau) -> ResumePanneau {
        ResumePanneau {
            id: p.id.clone(),
            gare: p.gare.clone(),
            type_panneau: p.type_panneau.clone(),
            voies: p.voies.clone(),
            variante: p.variante.clone(),
            etat: p.etat,
            textes: p.textes_connus(),
            bini: !p.bini.is_empty(),
            id_api: p.id_api,
            lieu: None,
            remarque: None,
            refus: None,
        }
    }
}

/// Tous les tableaux : Sierre, les importés, puis les 113 gares publiques sans
/// textes. Une voie déjà couverte par un tableau avec textes (même gare, même
/// type) est retirée de sa ligne générique.
pub fn lister(importes: &[Arc<Panneau>]) -> Vec<ResumePanneau> {
    let avec_textes: Vec<&Panneau> =
        std::iter::once(Panneau::sierre()).chain(importes).map(|p| &**p).filter(|p| p.textes_connus()).collect();
    let mut out: Vec<ResumePanneau> = std::iter::once(Panneau::sierre()).chain(importes).map(|p| ResumePanneau::de(p)).collect();
    for g in gares() {
        for p in &g.panneaux {
            let meme = |x: &&&Panneau| {
                x.type_panneau == p.type_panneau && (x.gare == g.gare || (g.id_api.is_some() && x.id_api == g.id_api))
            };
            let couvrants: Vec<&&Panneau> = avec_textes.iter().filter(meme).collect();
            if couvrants.iter().any(|x| x.voies.is_none()) {
                continue;
            }
            let couverte = |v: &String| couvrants.iter().any(|x| x.voies.as_ref().is_some_and(|c| c.contains(v)));
            let voies = p.voies.as_ref().map(|t| t.iter().filter(|v| !couverte(v)).cloned().collect::<Vec<_>>());
            if voies.as_ref().is_some_and(Vec::is_empty) {
                continue;
            }
            out.push(ResumePanneau {
                id: p.id.clone(),
                gare: g.gare.clone(),
                type_panneau: p.type_panneau.clone(),
                voies,
                variante: None,
                etat: EtatPanneau::NonControle,
                textes: false,
                bini: false,
                id_api: g.id_api,
                lieu: p.lieu.clone(),
                remarque: g.remarque.clone(),
                refus: dessin(&p.type_panneau).err(),
            });
        }
    }
    out
}

// ------------------------------------------------------------ fichiers importés

fn nom_fichier(chemin: &Path) -> String {
    chemin.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn refus(chemin: &Path, mut raisons: Vec<Message>) -> Message {
    let autres = raisons.len().saturating_sub(RAISONS_MAX);
    if autres > 0 {
        raisons.truncate(RAISONS_MAX);
        raisons.push(msg!("panneau.erreur.autres", n = autres));
    }
    msg!("panneau.refuse", fichier = nom_fichier(chemin), raisons = liste(raisons, POINT_VIRGULE))
}

fn lire_fichier(chemin: &Path) -> Result<(Panneau, Vec<u8>), Vec<Message>> {
    let illisible = |e: std::io::Error| vec![msg!("theme.erreur.fichier", erreur = e.to_string())];
    let octets = std::fs::metadata(chemin).map_err(illisible)?.len();
    if octets > TAILLE_MAX {
        return Err(vec![msg!("panneau.erreur.taille", octets = octets.to_string(), max = TAILLE_MAX.to_string())]);
    }
    let contenu = std::fs::read(chemin).map_err(illisible)?;
    Panneau::lire_octets(&contenu).map(|p| (p, contenu))
}

/// Un fichier du dossier des tableaux : son nom doit être `<id>.json`.
fn lire_nomme(chemin: &Path) -> Result<Arc<Panneau>, Message> {
    let (p, _) = lire_fichier(chemin).map_err(|raisons| refus(chemin, raisons))?;
    let attendu = format!("{}.json", p.id);
    if !nom_fichier(chemin).eq_ignore_ascii_case(&attendu) {
        return Err(refus(chemin, vec![msg!("panneau.erreur.nom_fichier", attendu = attendu)]));
    }
    Ok(Arc::new(p))
}

/// Fichiers `.json` d'un dossier, par nom (sans les sous-dossiers).
pub fn fichiers_json(dossier: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut chemins = Vec::new();
    for e in std::fs::read_dir(dossier)? {
        let chemin = e?.path();
        if chemin.is_file() && chemin.extension().is_some_and(|x| x.eq_ignore_ascii_case("json")) {
            chemins.push(chemin);
        }
    }
    chemins.sort();
    Ok(chemins)
}

/// Tableaux importés, un fichier `<id>.json` chacun : (valables, refus motivés).
/// Dossier absent : rien n'a encore été importé.
pub fn charger_dossier(dossier: &Path) -> (Vec<Arc<Panneau>>, Vec<Message>) {
    let chemins = match fichiers_json(dossier) {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Vec::new(), Vec::new()),
        Err(e) => {
            return (Vec::new(), vec![msg!("panneau.dossier_illisible", chemin = dossier.display().to_string(), erreur = e.to_string())]);
        }
    };
    let (mut panneaux, mut messages) = (Vec::new(), Vec::new());
    for chemin in chemins {
        match lire_nomme(&chemin) {
            Ok(p) => panneaux.push(p),
            Err(raison) => messages.push(raison),
        }
    }
    (panneaux, messages)
}

/// Importe des fichiers : chacun est validé seul, puis copié tel quel dans
/// `destination` sous `<id>.json` (écriture atomique ; un tableau déjà importé
/// est remplacé). Rend les identifiants importés et les refus motivés.
pub fn importer(fichiers: &[PathBuf], destination: &Path) -> (Vec<String>, Vec<Message>) {
    let (mut importes, mut refuses) = (Vec::new(), Vec::new());
    for chemin in fichiers {
        let resultat = lire_fichier(chemin).and_then(|(p, contenu)| {
            if importes.contains(&p.id) {
                return Err(vec![msg!("panneau.erreur.double", id = &p.id)]);
            }
            let inaccessible = |e: String| vec![msg!("theme.erreur.fichier", erreur = e)];
            let texte = std::str::from_utf8(&contenu).map_err(|e| inaccessible(e.to_string()))?;
            ecrire_texte_atomique(&destination.join(format!("{}.json", p.id)), texte, |t, d| std::fs::rename(t, d))
                .map_err(|e| inaccessible(e.to_string()))?;
            Ok(p.id)
        });
        match resultat {
            Ok(id) => importes.push(id),
            Err(raisons) => refuses.push(refus(chemin, raisons)),
        }
    }
    (importes, refuses)
}

// ------------------------------------------------------------ vue de l'interface

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ModuleVue {
    pub cle: String,
    pub nom: Message,
    pub fonction: Fonction,
    pub numero: u8,
    pub ligne: u8,
    pub x_mm: u32,
    pub y_mm: u32,
    pub largeur_mm: u32,
    pub hauteur_mm: u32,
    pub positions: usize,
    pub neutre: usize,
    /// Textes connus ; sinon l'interface montre les numéros.
    pub textes: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PaletteVue {
    pub position: usize,
    /// Position décrite par le tableau. Faux : son texte est inconnu.
    pub connue: bool,
    #[serde(flatten)]
    pub palette: Palette,
}

/// Le tableau tel que l'interface le dessine.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PanneauVue {
    #[serde(flatten)]
    pub resume: ResumePanneau,
    pub nom: Message,
    pub voie: Option<String>,
    pub mot_voie: Option<String>,
    pub ordre_prouve: bool,
    /// Ordre et nombre de palettes sûrs ou acceptés : sinon, l'interface demande
    /// l'accord avant le premier envoi, même si `ordre_prouve`.
    pub ordre_confirme: bool,
    /// Ce que l'interface ajoute à `panneau.ordres_confirmes` après l'accord.
    pub cle_ordre: String,
    /// Programmation des modules permise (Sierre seulement).
    pub ecritures: bool,
    /// Le tableau enregistré est introuvable : cette vue n'est qu'un dessin par
    /// défaut, toute opération est refusée pour cette raison.
    pub bloque: Option<Message>,
    pub lignes: u8,
    pub sans_plaque: bool,
    pub places_vides: Vec<PlaceVide>,
    /// Dans l'ordre du message.
    pub modules: Vec<ModuleVue>,
    /// Toutes les positions de chaque module, de 0 au neutre.
    pub palettes: BTreeMap<String, Vec<PaletteVue>>,
    /// État effectif, choix de l'utilisateur compris.
    pub obsoletes: BTreeMap<String, Vec<usize>>,
    /// Ce que l'interface enregistre dans `panneau.obsoletes_perso`.
    pub obsoletes_perso: ObsoletesPerso,
    pub bini_palettes: Vec<PaletteVisee>,
    pub raison_bini: Option<Message>,
    pub r4_attendu: String,
}

impl Panneau {
    pub fn vue(&self, ordre_confirme: bool, bloque: Option<Message>) -> PanneauVue {
        let palettes_de = |m: &ModulePanneau| -> Vec<PaletteVue> {
            if self.est_sierre() {
                let dessins = tables().palettes[&m.cle].iter().cloned().enumerate();
                return dessins.map(|(position, palette)| PaletteVue { position, connue: true, palette }).collect();
            }
            let bleue = || Palette {
                texte: String::new(),
                fond: FOND_NEUTRE.into(),
                couleur_texte: TEXTE_NEUTRE.into(),
                italique: false,
                oeil: false,
                zone_gauche: None,
                cartouche: None,
                zone_gauche_fond: None,
                zone_gauche_texte: None,
            };
            (0..m.positions)
                .map(|position| {
                    let palette = m.palettes.get(&position).cloned();
                    PaletteVue { position, connue: palette.is_some() || position == m.neutre(), palette: palette.unwrap_or_else(bleue) }
                })
                .collect()
        };
        PanneauVue {
            resume: ResumePanneau::de(self),
            nom: self.nom(),
            voie: self.voie.clone(),
            mot_voie: self.mot_voie.clone(),
            ordre_prouve: self.ordre_prouve,
            ordre_confirme: self.ordre_sur() || ordre_confirme,
            cle_ordre: self.cle_ordre(),
            ecritures: self.est_sierre() && bloque.is_none(),
            bloque,
            lignes: self.modules.iter().map(|m| m.ligne + 1).max().unwrap_or(0),
            sans_plaque: self.sans_plaque,
            places_vides: self.places_vides.clone(),
            modules: self
                .modules
                .iter()
                .map(|m| ModuleVue {
                    cle: m.cle.clone(),
                    nom: m.nom.clone(),
                    fonction: m.fonction,
                    numero: m.numero,
                    ligne: m.ligne,
                    x_mm: m.x_mm,
                    y_mm: m.y_mm,
                    largeur_mm: m.largeur_mm,
                    hauteur_mm: m.hauteur_mm,
                    positions: m.positions,
                    neutre: m.neutre(),
                    textes: !m.palettes.is_empty(),
                })
                .collect(),
            palettes: self.modules.iter().map(|m| (m.cle.clone(), palettes_de(m))).collect(),
            obsoletes: self.modules.iter().map(|m| (m.cle.clone(), m.obsoletes.iter().copied().collect())).collect(),
            obsoletes_perso: self.obsoletes_perso(),
            bini_palettes: self.bini.clone(),
            raison_bini: self.raison_bini(),
            r4_attendu: self.r4_attendu(),
        }
    }
}
