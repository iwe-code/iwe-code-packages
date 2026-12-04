use serde::{
    Deserialize, Deserializer,
    de::{MapAccess, Visitor},
};
use serde_json::Value;
use serde_saphyr::{Location, Spanned};
use std::{collections::BTreeMap, fmt};
#[derive(Default)]
pub(super) struct Rows(pub(super) BTreeMap<String, (Location, Value)>);

impl<'de> Deserialize<'de> for Rows {
    fn deserialize<D: Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        struct Keys;
        impl<'de> Visitor<'de> for Keys {
            type Value = Rows;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("package records")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Rows, A::Error> {
                let mut records = BTreeMap::new();
                while let Some(key) = map.next_key::<Spanned<String>>()? {
                    records.insert(key.value, (key.referenced, map.next_value()?));
                }
                Ok(Rows(records))
            }
        }
        de.deserialize_map(Keys)
    }
}
