//! YAML in JSON con un tetto. Gli alias (`*nome`) si espandono in copie: un file di 2 MB con un
//! elenco lungo richiamato migliaia di volte occuperebbe tutta la memoria del server.

use std::cell::Cell;

use serde::de::{DeserializeSeed, Deserializer, Error, MapAccess, SeqAccess, Visitor};
use serde_json::Value;

/// Valori, più i byte dei testi, dopo aver espanso gli alias.
const MAX_SIZE: usize = 20 << 20;

pub fn parse(yaml: &str) -> Result<Value, serde_norway::Error> {
    // prima si misura senza tenere niente, poi si legge
    let left = Cell::new(MAX_SIZE);
    Size(&left).deserialize(serde_norway::Deserializer::from_str(yaml))?;
    serde_norway::from_str(yaml)
}

#[derive(Clone, Copy)]
struct Size<'a>(&'a Cell<usize>);

impl Size<'_> {
    fn take<E: Error>(self, size: usize) -> Result<(), E> {
        let left = self.0.get().checked_sub(size);
        self.0
            .set(left.ok_or_else(|| E::custom("il contenuto è troppo grande"))?);
        Ok(())
    }
}

impl<'de> DeserializeSeed<'de> for Size<'_> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        // il peso di un valore vuoto in memoria, circa
        self.take(32)?;
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Size<'_> {
    type Value = ();
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("un valore")
    }
    fn visit_unit<E: Error>(self) -> Result<(), E> {
        Ok(())
    }
    fn visit_bool<E: Error>(self, _: bool) -> Result<(), E> {
        Ok(())
    }
    fn visit_i64<E: Error>(self, _: i64) -> Result<(), E> {
        Ok(())
    }
    fn visit_u64<E: Error>(self, _: u64) -> Result<(), E> {
        Ok(())
    }
    fn visit_f64<E: Error>(self, _: f64) -> Result<(), E> {
        Ok(())
    }
    fn visit_str<E: Error>(self, v: &str) -> Result<(), E> {
        self.take(v.len())
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        while seq.next_element_seed(self)?.is_some() {}
        Ok(())
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while map.next_key_seed(self)?.is_some() {
            map.next_value_seed(self)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn come_serde() {
        let yaml = "a: [1, -2, 1.5, true, null, 'x']\nb: &b {c: '01'}\nd: *b\n1: uno\n";
        assert_eq!(
            parse(yaml).unwrap(),
            serde_norway::from_str::<serde_json::Value>(yaml).unwrap()
        );
        assert!(parse("a: [1").is_err());
    }

    #[test]
    fn alias_senza_fine() {
        let yaml = format!(
            "a: &a [{}]\nb: [{}]\n",
            vec!["1"; 20_000].join(","),
            vec!["*a"; 20_000].join(",")
        );
        assert!(parse(&yaml).is_err());
    }
}
