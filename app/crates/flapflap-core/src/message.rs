//! Messages vers l'interface : une clé de `app/i18n/fr.json` et des paramètres.
//! L'interface les traduit dans la langue choisie (lot 3) ; `Display` rend le
//! français de référence, avec des espaces ordinaires, pour le journal sur
//! disque, les tests et les valeurs de contrôle Python (identiques au texte
//! d'avant les codes). Les noms du protocole (SOH, ERP, COTAP-I…) et les trames
//! ne sont jamais des clés : ils passent en paramètres.
//!
//! Construction : seulement par `msg!("clé", nom = valeur, ...)` ; le test
//! `tests/messages.rs` relit les sources et vérifie chaque clé et les noms de
//! ses paramètres. Mise en forme (`{:03}`, hexadécimal, listes de trames) :
//! faite à la construction, les paramètres sont du texte prêt à insérer.
//! Gabarits : `{nom}`, ou `{nom:<12}` (aligné à gauche sur 12 caractères).

use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt;
use std::sync::OnceLock;

/// Dictionnaires : une seule source, partagée avec l'interface (le français
/// est la référence ; les autres langues ont exactement ses clés).
const DICTIONNAIRES: [(&str, &str); 4] = [
    ("fr", include_str!("../../../i18n/fr.json")),
    ("de", include_str!("../../../i18n/de.json")),
    ("it", include_str!("../../../i18n/it.json")),
    ("en", include_str!("../../../i18n/en.json")),
];

/// Langues de l'interface (ISO 639-1), la référence en premier.
pub const LANGUES: [&str; 4] = ["fr", "de", "it", "en"];
/// Langue retenue quand aucune langue préférée de Windows n'est disponible.
pub const LANGUE_REPLI: &str = "en";

/// Construit un [`Message`] : `msg!("service.deconnecte")`,
/// `msg!("service.port_ouvert", port = nom, bauds = 9600)`.
#[macro_export]
macro_rules! msg {
    ($cle:literal $(, $nom:ident = $val:expr)* $(,)?) => {
        $crate::message::Message::new($cle)$(.avec(stringify!($nom), $val))*
    };
}

/// Séparateurs de [`Param::Liste`] (clés : leur texte dépend de la langue).
pub const VIRGULE: &str = "liste.virgule";
pub const POINT_VIRGULE: &str = "liste.point_virgule";

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Message {
    pub cle: String,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, Param>,
}

/// Paramètre d'un message : nombre, texte (jamais traduit : port, trame,
/// chemin, texte d'une palette), message imbriqué (traduit) ou liste
/// d'éléments joints par un séparateur (une clé, voir [`VIRGULE`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum Param {
    Nombre(i64),
    Texte(String),
    Message(Box<Message>),
    Liste { elements: Vec<Param>, sep: String },
}

/// Liste d'éléments joints par `sep` ([`VIRGULE`] ou [`POINT_VIRGULE`]).
pub fn liste<P: Into<Param>>(elements: impl IntoIterator<Item = P>, sep: &str) -> Param {
    Param::Liste { elements: elements.into_iter().map(Into::into).collect(), sep: sep.to_owned() }
}

impl Param {
    /// Texte du paramètre dans une langue (messages imbriqués et séparateurs
    /// traduits ; texte et nombres tels quels).
    pub fn rendre(&self, langue: &str) -> String {
        match self {
            Param::Nombre(n) => n.to_string(),
            Param::Texte(t) => t.clone(),
            Param::Message(m) => m.rendre(langue),
            Param::Liste { elements, sep } => {
                elements.iter().map(|e| e.rendre(langue)).collect::<Vec<_>>().join(&texte_cle(sep, langue))
            }
        }
    }
}

impl fmt::Display for Param {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.rendre("fr"))
    }
}

impl From<&str> for Param {
    fn from(s: &str) -> Self {
        Param::Texte(s.to_owned())
    }
}

impl From<String> for Param {
    fn from(s: String) -> Self {
        Param::Texte(s)
    }
}

impl From<&String> for Param {
    fn from(s: &String) -> Self {
        Param::Texte(s.clone())
    }
}

impl From<&Message> for Param {
    fn from(m: &Message) -> Self {
        Param::Message(Box::new(m.clone()))
    }
}

impl From<Message> for Param {
    fn from(m: Message) -> Self {
        Param::Message(Box::new(m))
    }
}

macro_rules! depuis_entier {
    ($($t:ty),*) => {$(
        impl From<$t> for Param {
            fn from(n: $t) -> Self {
                Param::Nombre(n as i64)
            }
        }
    )*};
}
depuis_entier!(i32, i64, u8, u16, u32, usize);

impl Message {
    pub fn new(cle: &str) -> Self {
        Message { cle: cle.to_owned(), params: BTreeMap::new() }
    }

    /// Ajoute un paramètre (`{nom}` dans le gabarit).
    pub fn avec(mut self, nom: &str, valeur: impl Into<Param>) -> Self {
        self.params.insert(nom.to_owned(), valeur.into());
        self
    }
}

/// Un message peut voyager dans une `io::Error` (erreur de protocole) et en
/// être retiré tel quel par [`depuis_io`].
impl std::error::Error for Message {}

/// Message d'une erreur d'entrée-sortie : celui qu'elle porte (erreur de
/// protocole du cœur), sinon son texte (système, pilote) tel quel.
pub fn depuis_io(e: &std::io::Error) -> Message {
    match e.get_ref().and_then(|r| r.downcast_ref::<Message>()) {
        Some(m) => m.clone(),
        None => msg!("brut", texte = e.to_string()),
    }
}

/// Dictionnaire d'une langue (langue inconnue : le français).
pub fn dictionnaire(langue: &str) -> &'static BTreeMap<String, Value> {
    static D: OnceLock<BTreeMap<&'static str, BTreeMap<String, Value>>> = OnceLock::new();
    let tous = D.get_or_init(|| {
        DICTIONNAIRES
            .iter()
            .map(|(l, texte)| (*l, serde_json::from_str(texte).unwrap_or_else(|e| panic!("app/i18n/{l}.json illisible : {e}"))))
            .collect()
    });
    tous.get(langue).unwrap_or(&tous["fr"])
}

/// La clé existe-t-elle dans le dictionnaire de référence ?
pub fn existe(cle: &str) -> bool {
    dictionnaire("fr").contains_key(cle)
}

/// Catégorie de pluriel (CLDR, nombres entiers) : français 0 et 1 → one,
/// italien 1 → one ; dans ces deux langues, multiples non nuls de un million
/// → many ; allemand et anglais 1 → one ; sinon other. Mêmes résultats
/// qu'Intl.PluralRules (vérifié avec Node 24).
pub fn categorie_pluriel(langue: &str, n: i64) -> &'static str {
    let a = n.unsigned_abs();
    let million = a != 0 && a.is_multiple_of(1_000_000);
    match langue {
        "fr" if a <= 1 => "one",
        "fr" | "it" if million => "many",
        _ if a == 1 => "one",
        _ => "other",
    }
}

/// Texte d'une clé sans paramètre (séparateurs de liste), repli sur le français.
fn texte_cle(cle: &str, langue: &str) -> String {
    match dictionnaire(langue).get(cle).or_else(|| dictionnaire("fr").get(cle)) {
        Some(Value::String(s)) => s.clone(),
        _ => cle.to_owned(),
    }
}

fn gabarit(m: &Message, langue: &str) -> String {
    match dictionnaire(langue).get(&m.cle).or_else(|| dictionnaire("fr").get(&m.cle)) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Object(formes)) => {
            let n = match m.params.get("n") {
                Some(Param::Nombre(n)) => *n,
                _ => 0,
            };
            formes
                .get(categorie_pluriel(langue, n))
                .or_else(|| formes.get("other"))
                .and_then(Value::as_str)
                .unwrap_or(&m.cle)
                .to_owned()
        }
        _ => m.cle.clone(),
    }
}

/// Langue de l'interface pour la liste des langues préférées de Windows
/// (« de-CH », « fr-FR »…) : la première prise en charge, sinon l'anglais.
pub fn langue_preferee(systeme: &[String]) -> &'static str {
    systeme
        .iter()
        .filter_map(|l| {
            let primaire = l.split(['-', '_']).next().unwrap_or_default().to_ascii_lowercase();
            LANGUES.iter().find(|x| **x == primaire).copied()
        })
        .next()
        .unwrap_or(LANGUE_REPLI)
}

/// Langue effective d'un choix des préférences (« systeme », un code, ou
/// « pseudo » : le Rust rend alors le français).
pub fn resoudre_langue(choix: &str, systeme: &[String]) -> &'static str {
    match LANGUES.iter().find(|l| **l == choix) {
        Some(l) => l,
        None if choix == "pseudo" => "fr",
        None => langue_preferee(systeme),
    }
}

/// `nom` ou `nom:<12` -> (nom, largeur minimale).
fn espace_reserve(s: &str) -> Option<(&str, usize)> {
    let (nom, largeur) = match s.split_once(":<") {
        Some((n, l)) => (n, l.parse().ok()?),
        None => (s, 0),
    };
    (!nom.is_empty() && nom.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).then_some((nom, largeur))
}

/// Noms des paramètres d'un gabarit (`{nom}`, `{nom:<12}`), pour les tests.
pub fn noms_parametres(gabarit: &str) -> Vec<String> {
    let mut noms = Vec::new();
    let mut reste = gabarit;
    while let Some(debut) = reste.find('{') {
        let apres = &reste[debut + 1..];
        match apres.find('}') {
            Some(fin) => {
                if let Some((nom, _)) = espace_reserve(&apres[..fin]) {
                    if !noms.iter().any(|n| n == nom) {
                        noms.push(nom.to_owned());
                    }
                }
                reste = &apres[fin + 1..];
            }
            None => break,
        }
    }
    noms
}

impl Message {
    /// Texte du message dans une langue (titre de la fenêtre ; l'interface
    /// rend elle-même les messages qu'elle reçoit).
    pub fn rendre(&self, langue: &str) -> String {
        let g = gabarit(self, langue);
        let mut sortie = String::with_capacity(g.len());
        let mut reste = g.as_str();
        while let Some(debut) = reste.find('{') {
            sortie.push_str(&reste[..debut]);
            let apres = &reste[debut + 1..];
            match apres.find('}').and_then(|fin| espace_reserve(&apres[..fin]).map(|e| (fin, e))) {
                Some((fin, (nom, largeur))) => {
                    match self.params.get(nom) {
                        Some(p) => {
                            let t = p.rendre(langue);
                            let n = t.chars().count();
                            sortie.push_str(&t);
                            sortie.extend(std::iter::repeat_n(' ', largeur.saturating_sub(n)));
                        }
                        None => {
                            sortie.push('{');
                            sortie.push_str(&apres[..fin]);
                            sortie.push('}');
                        }
                    }
                    reste = &apres[fin + 1..];
                }
                _ => {
                    sortie.push('{');
                    reste = apres;
                }
            }
        }
        sortie.push_str(reste);
        sortie
    }
}

/// Français de référence, avec des espaces ordinaires : journal sur disque,
/// tests, valeurs de contrôle Python, trames d'or.
impl fmt::Display for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.rendre("fr"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rendu_francais_parametres_et_imbrication() {
        let m = Message::new("ports.absent").avec("port", "COM7");
        assert_eq!(m.to_string(), "COM7 (absent)");
        let e = Message::new("reglages.erreur").avec("chemin", "x.json").avec("erreur", Message::new("ports.absent").avec("port", "COM1"));
        assert_eq!(e.to_string(), "Réglages (x.json) : COM1 (absent)");
        assert_eq!(Message::new("cle.inconnue").to_string(), "cle.inconnue");
        // paramètre manquant : laissé visible plutôt que perdu
        assert_eq!(Message::new("ports.absent").to_string(), "{port} (absent)");
    }

    #[test]
    fn pluriels_du_francais() {
        let m = |n: i64| Message::new("relu.ecarts").avec("n", n).avec("liste", "x").to_string();
        assert_eq!(m(1), "Relu : 1 écart — x");
        assert_eq!(m(2), "Relu : 2 écarts — x");
        let c = |l: &str| [0, 1, 2, 1_000_000, 2_000_000].map(|n| categorie_pluriel(l, n));
        // valeurs d'Intl.PluralRules (Node 24) pour 0, 1, 2, 1e6, 2e6
        assert_eq!(c("fr"), ["one", "one", "other", "many", "many"]);
        assert_eq!(c("it"), ["other", "one", "other", "many", "many"]);
        assert_eq!(c("de"), ["other", "one", "other", "other", "other"]);
        assert_eq!(c("en"), ["other", "one", "other", "other", "other"]);
    }

    #[test]
    fn alignement_listes_et_erreurs_d_entree_sortie() {
        assert_eq!(liste(["a", "b"], VIRGULE).to_string(), "a, b");
        assert_eq!(liste(["a", "b"], POINT_VIRGULE).to_string(), "a ; b");
        assert_eq!(espace_reserve("module:<12"), Some(("module", 12)));
        assert_eq!(espace_reserve("x y"), None);
        assert_eq!(noms_parametres("{a} et {b:<4} {a}"), ["a", "b"]);
        let e = std::io::Error::new(std::io::ErrorKind::InvalidInput, msg!("ports.absent", port = "COM3"));
        assert_eq!(e.to_string(), "COM3 (absent)");
        assert_eq!(depuis_io(&e), msg!("ports.absent", port = "COM3"));
        let os = std::io::Error::other("Accès refusé");
        assert_eq!(depuis_io(&os), msg!("brut", texte = "Accès refusé"));
    }

    #[test]
    fn serialisation_pour_l_interface() {
        let m = Message::new("ports.absent").avec("port", "COM7").avec("n", 3u8);
        assert_eq!(serde_json::to_value(&m).unwrap(), serde_json::json!({ "cle": "ports.absent", "params": { "n": 3, "port": "COM7" } }));
        assert_eq!(serde_json::to_value(Message::new("etat.pret")).unwrap(), serde_json::json!({ "cle": "etat.pret" }));
    }
}
