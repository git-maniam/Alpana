//! Validated literal input for OpenTofu inspector fields.
use alp_core::tofu::TofuValue;
use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::Value;
use std::fmt;

struct Literal(TofuValue);
impl<'de> Deserialize<'de> for Literal {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Literal;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a JSON literal")
            }
            fn visit_bool<E: de::Error>(self, v: bool) -> Result<Literal, E> {
                Ok(Literal(TofuValue::Bool { value: v }))
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Literal, E> {
                Ok(Literal(TofuValue::Number {
                    value: v.to_string(),
                }))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Literal, E> {
                Ok(Literal(TofuValue::Number {
                    value: v.to_string(),
                }))
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Literal, E> {
                if !v.is_finite() {
                    return Err(E::custom("non-finite number"));
                }
                Ok(Literal(TofuValue::Number {
                    value: v.to_string(),
                }))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Literal, E> {
                Ok(Literal(TofuValue::String {
                    value: v.to_owned(),
                }))
            }
            fn visit_string<E: de::Error>(self, v: String) -> Result<Literal, E> {
                Ok(Literal(TofuValue::String { value: v }))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Literal, A::Error> {
                let mut values = Vec::new();
                while let Some(Literal(v)) = a.next_element()? {
                    values.push(v);
                    if values.len() > 1024 {
                        return Err(de::Error::custom("too many values"));
                    }
                }
                Ok(Literal(TofuValue::List { value: values }))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Literal, A::Error> {
                let mut values = indexmap::IndexMap::new();
                while let Some((key, Literal(value))) = a.next_entry::<String, Literal>()? {
                    if !safe_key(&key) {
                        return Err(de::Error::custom("invalid or sensitive property name"));
                    }
                    if values.insert(key, value).is_some() {
                        return Err(de::Error::custom("duplicate property"));
                    }
                    if values.len() > 1024 {
                        return Err(de::Error::custom("too many properties"));
                    }
                }
                Ok(Literal(TofuValue::Object { value: values }))
            }
        }
        d.deserialize_any(V)
    }
}
pub(crate) fn safe_key(k: &str) -> bool {
    let lower = k.to_ascii_lowercase();
    !k.is_empty()
        && k.len() <= 128
        && k.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
        && !matches!(
            lower.as_str(),
            "count"
                | "for_each"
                | "provider"
                | "lifecycle"
                | "depends_on"
                | "provisioner"
                | "connection"
        )
        && ![
            "password",
            "secret",
            "credential",
            "private_key",
            "access_key",
            "token",
        ]
        .iter()
        .any(|p| lower.contains(p))
}
fn parse(text: &str) -> Result<TofuValue, String> {
    if text.len() > 65536 {
        return Err("JSON is too large".into());
    }
    let mut value = serde_json::from_str::<Literal>(text)
        .map_err(|e| e.to_string())?
        .0;
    keep_digits(&mut value, &mut number_tokens(text).into_iter());
    Ok(value)
}
/// The numbers of a valid JSON document as written, in document order.
fn number_tokens(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let (mut out, mut i, mut quoted) = (Vec::new(), 0, false);
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if quoted => i += 1,
            b'"' => quoted = !quoted,
            b'-' | b'0'..=b'9' if !quoted => {
                let start = i;
                while bytes.get(i).is_some_and(|c| b"+-.eE0123456789".contains(c)) {
                    i += 1;
                }
                out.push(&text[start..i]);
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    out
}
/// serde rounds long numbers through `f64`; put the written digits back.
fn keep_digits<'a>(value: &mut TofuValue, tokens: &mut impl Iterator<Item = &'a str>) {
    match value {
        TofuValue::Number { value } => {
            if let Some(token) = tokens.next() {
                token.clone_into(value);
            }
        }
        TofuValue::List { value } => value.iter_mut().for_each(|v| keep_digits(v, tokens)),
        TofuValue::Object { value } => value.values_mut().for_each(|v| keep_digits(v, tokens)),
        _ => {}
    }
}
pub fn parse_object(text: &str) -> Result<Vec<(String, TofuValue)>, String> {
    match parse(text)? {
        TofuValue::Object { value } if !value.is_empty() => Ok(value.into_iter().collect()),
        _ => Err("Expected a JSON object".into()),
    }
}
pub fn display(value: &TofuValue) -> Option<String> {
    match value {
        TofuValue::String { value } => Some(value.clone()),
        TofuValue::Bool { value } => Some(value.to_string()),
        TofuValue::Number { value } => Some(value.clone()),
        TofuValue::List { .. } | TofuValue::Object { .. } => json_text(value),
        _ => None,
    }
}
/// Compact JSON with each number's digits unchanged.
fn json_text(v: &TofuValue) -> Option<String> {
    let string = |s: &str| serde_json::to_string(s).ok();
    match v {
        TofuValue::String { value } => string(value),
        TofuValue::Bool { value } => Some(value.to_string()),
        TofuValue::Number { value } => serde_json::from_str::<serde_json::Number>(value)
            .is_ok()
            .then(|| value.clone()),
        TofuValue::List { value } => {
            let items: Option<Vec<_>> = value.iter().map(json_text).collect();
            Some(format!("[{}]", items?.join(",")))
        }
        TofuValue::Object { value } => {
            let members: Option<Vec<_>> = value
                .iter()
                .map(|(k, v)| Some(format!("{}:{}", string(k)?, json_text(v)?)))
                .collect();
            Some(format!("{{{}}}", members?.join(",")))
        }
        _ => None,
    }
}
pub fn parse_field(text: &str, ty: &Value) -> Result<TofuValue, String> {
    let v = if ty.as_str() == Some("string") {
        if text.len() > 65536 {
            return Err("Value is too large".into());
        }
        TofuValue::String {
            value: text.to_owned(),
        }
    } else {
        parse(text)?
    };
    if matches_type(&v, ty) {
        Ok(v)
    } else {
        Err("Value does not match provider type".into())
    }
}
pub fn matches_type(v: &TofuValue, ty: &Value) -> bool {
    match (v, ty) {
        (TofuValue::String { .. }, Value::String(s)) if s == "string" => true,
        (TofuValue::Bool { .. }, Value::String(s)) if s == "bool" => true,
        (TofuValue::Number { .. }, Value::String(s)) if s == "number" => true,
        (TofuValue::List { value }, Value::Array(a))
            if a.len() == 2 && matches!(a[0].as_str(), Some("list" | "set")) =>
        {
            value.iter().all(|x| matches_type(x, &a[1]))
        }
        (TofuValue::List { value }, Value::Array(a)) if a.len() == 2 && a[0] == "tuple" => {
            a[1].as_array().is_some_and(|types| {
                types.len() == value.len()
                    && value.iter().zip(types).all(|(v, t)| matches_type(v, t))
            })
        }
        (TofuValue::Object { value }, Value::Array(a)) if a.len() == 2 && a[0] == "map" => {
            value.values().all(|v| matches_type(v, &a[1]))
        }
        (TofuValue::Object { value }, Value::Array(a)) if a.len() == 2 && a[0] == "object" => {
            a[1].as_object().is_some_and(|types| {
                types.len() == value.len()
                    && value
                        .iter()
                        .all(|(k, v)| types.get(k).is_some_and(|t| matches_type(v, t)))
            })
        }
        _ => false,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn long_numbers_keep_their_digits() {
        let list = serde_json::json!(["list", "number"]);
        let text = "[12345678901234567890123,0.1234567890123456789,1.50,-2E+3]";
        let value = parse_field(text, &list).unwrap();
        assert_eq!(display(&value).as_deref(), Some(text));
        assert_eq!(crate::write::value(&value), text.replace(',', ", "));
        let object = parse_object(r#"{"a":"7 \" 8","b":{"c":9007199254740993}}"#).unwrap();
        assert_eq!(
            display(&object[1].1).as_deref(),
            Some(r#"{"c":9007199254740993}"#)
        );
    }
    #[test]
    fn json_safety_and_types() {
        assert!(parse_object(r#"{"x":1,"x":2}"#).is_err());
        assert!(parse_object(r#"{"x":{"password":"x"}}"#).is_err());
        assert!(parse_object(r#"{"lifecycle":{}}"#).is_err());
        assert!(parse_object(r#"{"x":null}"#).is_err());
        assert!(parse_field("[1,2]", &serde_json::json!(["list", "number"])).is_ok());
        assert!(parse_field("[1,\"x\"]", &serde_json::json!(["list", "number"])).is_err());
        assert_eq!(
            display(&parse_field("a", &serde_json::json!("string")).unwrap()).as_deref(),
            Some("a")
        );
    }
}
