//! Lecture JSON qui refuse une clé écrite deux fois : `serde_json` garde la
//! dernière sans rien dire, alors que le fichier se contredit.

use serde::de::{Deserialize, Deserializer, Error, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};
use std::fmt;

/// Contenu d'un fichier, avec ou sans BOM UTF-8.
pub fn lire(octets: &[u8]) -> Result<Value, serde_json::Error> {
    let octets = octets.strip_prefix(b"\xEF\xBB\xBF".as_slice()).unwrap_or(octets);
    serde_json::from_slice::<SansDoublon>(octets).map(|v| v.0)
}

struct SansDoublon(Value);

impl<'de> Deserialize<'de> for SansDoublon {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(Visiteur).map(SansDoublon)
    }
}

struct Visiteur;

impl<'de> Visitor<'de> for Visiteur {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_bool<E>(self, v: bool) -> Result<Value, E> {
        Ok(v.into())
    }

    fn visit_i64<E>(self, v: i64) -> Result<Value, E> {
        Ok(v.into())
    }

    fn visit_u64<E>(self, v: u64) -> Result<Value, E> {
        Ok(v.into())
    }

    fn visit_f64<E>(self, v: f64) -> Result<Value, E> {
        Ok(v.into())
    }

    fn visit_str<E>(self, v: &str) -> Result<Value, E> {
        Ok(v.into())
    }

    fn visit_string<E>(self, v: String) -> Result<Value, E> {
        Ok(v.into())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut acces: A) -> Result<Value, A::Error> {
        let mut liste = Vec::new();
        while let Some(SansDoublon(v)) = acces.next_element()? {
            liste.push(v);
        }
        Ok(Value::Array(liste))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut acces: A) -> Result<Value, A::Error> {
        let mut objet = Map::new();
        while let Some(cle) = acces.next_key::<String>()? {
            if objet.contains_key(&cle) {
                // en anglais, comme les autres erreurs de serde_json
                return Err(A::Error::custom(format_args!("duplicate key `{}`", cle.chars().take(40).collect::<String>())));
            }
            let SansDoublon(v) = acces.next_value()?;
            objet.insert(cle, v);
        }
        Ok(Value::Object(objet))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comme_serde_json_sauf_les_cles_en_double() {
        for t in [r#"{"a":[1,-2,3.5,null,true,"é\n"],"b":{"a":{}},"c":18446744073709551615}"#, "[]", "3", "\"x\""] {
            assert_eq!(lire(t.as_bytes()).unwrap(), serde_json::from_str::<Value>(t).unwrap());
        }
        assert_eq!(lire(b"\xEF\xBB\xBF{}").unwrap(), serde_json::json!({}));
        for t in [r#"{"a":1,"a":1}"#, r#"[{"b":{"a":1,"c":2,"a":3}}]"#] {
            let e = lire(t.as_bytes()).unwrap_err().to_string();
            assert!(e.starts_with("duplicate key `a` at line 1"), "{e}");
        }
        for t in ["", "{", "{} x", "\0\0", "{\"a\":\"\u{1}\"}"] {
            assert!(lire(t.as_bytes()).is_err(), "{t:?}");
        }
        assert!(lire(b"{\"a\":\"Z\xFCrich\"}").is_err());
        assert!(lire(format!("{}1", "[".repeat(100_000)).as_bytes()).is_err());
    }
}
