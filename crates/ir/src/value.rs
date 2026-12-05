//! Attribute values and quantities.
//!
//! Parts and connections carry `attrs`: named facts with a type. A value is
//! text, a number or yes/no. A text value that reads as a number with a
//! unit (`"28 N·m"`) is a **quantity**: Rosetta converts within a
//! dimension and refuses to compare across them.

use schemars::JsonSchema;
use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;
use std::ops::{Deref, DerefMut};

/// What a [`Value`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ValueType {
    Text,
    Number,
    Bool,
}

/// One attribute value: text, a number or yes/no. It reads as text (it
/// derefs to `str`), and is written to JSON as its own type.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Value {
    text: String,
    ty: ValueType,
}

impl Value {
    pub fn text(s: impl Into<String>) -> Value {
        Value {
            text: s.into(),
            ty: ValueType::Text,
        }
    }

    /// A number. Whole numbers are written without a fraction.
    pub fn number(n: f64) -> Value {
        let text = if n.fract() == 0.0 && n.abs() < 1e15 {
            format!("{}", n as i64)
        } else {
            format!("{n}")
        };
        Value {
            text,
            ty: ValueType::Number,
        }
    }

    pub fn bool(b: bool) -> Value {
        Value {
            text: b.to_string(),
            ty: ValueType::Bool,
        }
    }

    pub fn ty(&self) -> ValueType {
        self.ty
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// The number, when the value is one.
    pub fn as_f64(&self) -> Option<f64> {
        (self.ty == ValueType::Number)
            .then(|| self.text.parse().ok())
            .flatten()
    }

    pub fn as_bool(&self) -> Option<bool> {
        (self.ty == ValueType::Bool).then(|| self.text == "true")
    }

    /// The value as a quantity: a number is a plain count, and text is
    /// read as a number with a unit.
    pub fn quantity(&self) -> Option<Quantity> {
        match self.ty {
            ValueType::Number => self.as_f64().map(Quantity::count),
            ValueType::Text => Quantity::parse(&self.text),
            ValueType::Bool => None,
        }
    }
}

impl Deref for Value {
    type Target = str;
    fn deref(&self) -> &str {
        &self.text
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl PartialEq<str> for Value {
    fn eq(&self, other: &str) -> bool {
        self.text == other
    }
}

impl PartialEq<&str> for Value {
    fn eq(&self, other: &&str) -> bool {
        self.text == *other
    }
}

impl From<String> for Value {
    fn from(s: String) -> Value {
        Value::text(s)
    }
}

impl From<&String> for Value {
    fn from(s: &String) -> Value {
        Value::text(s.clone())
    }
}

impl From<&str> for Value {
    fn from(s: &str) -> Value {
        Value::text(s)
    }
}

impl From<bool> for Value {
    fn from(b: bool) -> Value {
        Value::bool(b)
    }
}

impl From<f64> for Value {
    fn from(n: f64) -> Value {
        Value::number(n)
    }
}

impl From<u32> for Value {
    fn from(n: u32) -> Value {
        Value::number(f64::from(n))
    }
}

impl From<Value> for String {
    fn from(v: Value) -> String {
        v.text
    }
}

impl Serialize for Value {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self.ty {
            ValueType::Text => s.serialize_str(&self.text),
            ValueType::Bool => s.serialize_bool(self.text == "true"),
            ValueType::Number => match self.text.parse::<i64>() {
                Ok(i) => s.serialize_i64(i),
                Err(_) => s.serialize_f64(self.text.parse().unwrap_or(0.0)),
            },
        }
    }
}

impl<'de> Deserialize<'de> for Value {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Value, D::Error> {
        struct V;
        impl Visitor<'_> for V {
            type Value = Value;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("text, a number or true/false")
            }
            fn visit_str<E: de::Error>(self, s: &str) -> Result<Value, E> {
                Ok(Value::text(s))
            }
            fn visit_bool<E: de::Error>(self, b: bool) -> Result<Value, E> {
                Ok(Value::bool(b))
            }
            fn visit_i64<E: de::Error>(self, n: i64) -> Result<Value, E> {
                Ok(Value::number(n as f64))
            }
            fn visit_u64<E: de::Error>(self, n: u64) -> Result<Value, E> {
                Ok(Value::number(n as f64))
            }
            fn visit_f64<E: de::Error>(self, n: f64) -> Result<Value, E> {
                Ok(Value::number(n))
            }
        }
        d.deserialize_any(V)
    }
}

impl JsonSchema for Value {
    fn schema_name() -> Cow<'static, str> {
        "Value".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "description": "An attribute value: text, a number or true/false. Text such as `28 N·m` is read as a quantity.",
            "type": ["string", "number", "boolean"],
        })
    }
}

/// Named facts about a part or a connection.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct Attrs(BTreeMap<String, Value>);

impl Attrs {
    /// Set an attribute. Text, numbers and booleans all convert.
    pub fn insert(&mut self, key: String, value: impl Into<Value>) -> Option<Value> {
        self.0.insert(key, value.into())
    }

    /// The attribute as text.
    pub fn text(&self, key: &str) -> Option<&str> {
        self.0.get(key).map(Value::as_str)
    }
}

impl Deref for Attrs {
    type Target = BTreeMap<String, Value>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for Attrs {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl IntoIterator for Attrs {
    type Item = (String, Value);
    type IntoIter = std::collections::btree_map::IntoIter<String, Value>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a Attrs {
    type Item = (&'a String, &'a Value);
    type IntoIter = std::collections::btree_map::Iter<'a, String, Value>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl Extend<(String, Value)> for Attrs {
    fn extend<T: IntoIterator<Item = (String, Value)>>(&mut self, iter: T) {
        self.0.extend(iter);
    }
}

/// What a unit measures. Quantities compare only within one dimension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dimension {
    Count,
    Length,
    Mass,
    Angle,
    Time,
    Force,
    Torque,
    Speed,
    AngularSpeed,
    Frequency,
    Data,
}

/// The fixed unit table: symbol, dimension, and how many base units one
/// is. The first unit of a dimension is its base. It grows one unit at a
/// time.
const UNITS: &[(&str, Dimension, f64)] = &[
    ("m", Dimension::Length, 1.0),
    ("mm", Dimension::Length, 1e-3),
    ("cm", Dimension::Length, 1e-2),
    ("km", Dimension::Length, 1e3),
    ("kg", Dimension::Mass, 1.0),
    ("g", Dimension::Mass, 1e-3),
    ("rad", Dimension::Angle, 1.0),
    ("deg", Dimension::Angle, std::f64::consts::PI / 180.0),
    ("s", Dimension::Time, 1.0),
    ("ms", Dimension::Time, 1e-3),
    ("min", Dimension::Time, 60.0),
    ("h", Dimension::Time, 3600.0),
    ("N", Dimension::Force, 1.0),
    ("N·m", Dimension::Torque, 1.0),
    ("N*m", Dimension::Torque, 1.0),
    ("Nm", Dimension::Torque, 1.0),
    ("m/s", Dimension::Speed, 1.0),
    ("rad/s", Dimension::AngularSpeed, 1.0),
    (
        "deg/s",
        Dimension::AngularSpeed,
        std::f64::consts::PI / 180.0,
    ),
    ("Hz", Dimension::Frequency, 1.0),
    ("kHz", Dimension::Frequency, 1e3),
    ("B", Dimension::Data, 1.0),
    ("KB", Dimension::Data, 1e3),
    ("MB", Dimension::Data, 1e6),
    ("GB", Dimension::Data, 1e9),
    ("KiB", Dimension::Data, 1024.0),
    ("MiB", Dimension::Data, 1_048_576.0),
    ("GiB", Dimension::Data, 1_073_741_824.0),
];

/// A number with a unit from the fixed table, or a plain count.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quantity {
    /// The number as written.
    pub value: f64,
    /// The unit as written; empty for a count.
    pub unit: &'static str,
    pub dimension: Dimension,
    /// The number in the dimension's base unit.
    pub base: f64,
}

impl Quantity {
    pub fn count(n: f64) -> Quantity {
        Quantity {
            value: n,
            unit: "",
            dimension: Dimension::Count,
            base: n,
        }
    }

    /// Read `28 N·m`, `0.5m` or `12`. `None` when the text is not a number
    /// followed by nothing or by a unit from the table.
    pub fn parse(s: &str) -> Option<Quantity> {
        let s = s.trim();
        if let Ok(n) = s.parse::<f64>() {
            return n.is_finite().then(|| Quantity::count(n));
        }
        // The longest unit the text ends with, after a number.
        UNITS
            .iter()
            .filter(|(u, _, _)| s.ends_with(u))
            .filter_map(|(sym, dimension, factor)| {
                let value: f64 = s[..s.len() - sym.len()].trim_end().parse().ok()?;
                value.is_finite().then_some(Quantity {
                    value,
                    unit: sym,
                    dimension: *dimension,
                    base: value * factor,
                })
            })
            .max_by_key(|q| q.unit.len())
    }

    /// Compare with another quantity of the same dimension; `None` across
    /// dimensions.
    pub fn compare(&self, other: &Quantity) -> Option<std::cmp::Ordering> {
        if self.dimension != other.dimension {
            return None;
        }
        // Tolerate rounding from unit conversion.
        let scale = self.base.abs().max(other.base.abs()).max(1e-12);
        if ((self.base - other.base) / scale).abs() < 1e-9 {
            Some(std::cmp::Ordering::Equal)
        } else {
            self.base.partial_cmp(&other.base)
        }
    }
}

impl fmt::Display for Quantity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.unit.is_empty() {
            write!(f, "{}", self.value)
        } else {
            write!(f, "{} {}", self.value, self.unit)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering;

    #[test]
    fn values_keep_their_type_through_json() {
        let mut a = Attrs::default();
        a.insert("protocol".into(), "grpc");
        a.insert("port".into(), 8443u32);
        a.insert("tls".into(), true);
        a.insert("ratio".into(), 0.5);
        let json = serde_json::to_string(&a).unwrap();
        assert_eq!(
            json,
            r#"{"port":8443,"protocol":"grpc","ratio":0.5,"tls":true}"#
        );
        let back: Attrs = serde_json::from_str(&json).unwrap();
        assert_eq!(back, a);
        assert_eq!(back.text("port"), Some("8443"));
        assert_eq!(back["port"].as_f64(), Some(8443.0));
        assert_eq!(back["tls"].as_bool(), Some(true));
        assert_eq!(&*back["protocol"], "grpc");
    }

    #[test]
    fn quantities_convert_within_a_dimension_only() {
        let q = |s| Quantity::parse(s).unwrap();
        assert_eq!(q("0.5 m").compare(&q("300 mm")), Some(Ordering::Greater));
        assert_eq!(
            q("180 deg").compare(&q("3.141592653589793 rad")),
            Some(Ordering::Equal)
        );
        assert_eq!(q("28 N·m").compare(&q("28Nm")), Some(Ordering::Equal));
        assert_eq!(q("2 GB").compare(&q("512 MB")), Some(Ordering::Greater));
        assert_eq!(q("3").dimension, Dimension::Count);
        assert_eq!(q("-1.5e-3 s").base, -0.0015);
        assert_eq!(q("5 m").compare(&q("5 kg")), None, "length against mass");
        assert!(Quantity::parse("postgres").is_none());
        assert!(Quantity::parse("15 parsecs").is_none());
        assert!(Quantity::parse("v2").is_none());
    }

    #[test]
    fn a_value_reads_as_a_quantity() {
        assert_eq!(
            Value::from("28 N·m").quantity().unwrap().dimension,
            Dimension::Torque
        );
        assert_eq!(
            Value::number(4.0).quantity().unwrap().dimension,
            Dimension::Count
        );
        assert!(Value::bool(true).quantity().is_none());
    }
}
