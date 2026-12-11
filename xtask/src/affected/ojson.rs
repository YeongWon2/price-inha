//! 차례를 지키는 JSON 값. 옛 파이썬(`json.loads` · `json.dumps(indent=1, ensure_ascii=False)`)처럼
//! 객체 열쇠의 차례를 그대로 두고 읽고 쓴다(.pipeline/cache/passed.json · .pipeline/flaky.json).

use std::fmt;

use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::ser::{Serialize, SerializeMap, SerializeSeq, Serializer};

/// JSON 값 하나. 객체는 열쇠 차례를 지킨다.
#[derive(Debug, Clone, PartialEq)]
pub enum J {
    /// null
    Null,
    /// 참 · 거짓
    Bool(bool),
    /// 수
    Num(serde_json::Number),
    /// 글
    Str(String),
    /// 배열
    Arr(Vec<J>),
    /// 객체(차례대로)
    Obj(Vec<(String, J)>),
}

impl J {
    /// 객체에서 열쇠의 값.
    pub fn get(&self, key: &str) -> Option<&J> {
        match self {
            J::Obj(kv) => kv.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// 글이면 그 글.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            J::Str(s) => Some(s),
            _ => None,
        }
    }

    /// 객체에 열쇠를 넣는다. 있으면 그 자리에서 바꾸고, 없으면 끝에 붙인다(파이썬 dict 와 같다).
    pub fn set(&mut self, key: &str, val: J) {
        if let J::Obj(kv) = self {
            if let Some(slot) = kv.iter_mut().find(|(k, _)| k == key) {
                slot.1 = val;
            } else {
                kv.push((key.to_string(), val));
            }
        }
    }

    /// 글 배열을 만든다.
    pub fn strs(items: &[String]) -> J {
        J::Arr(items.iter().map(|s| J::Str(s.clone())).collect())
    }

    /// 글을 읽는다. 객체가 아니거나 깨졌으면 빈 객체(옛 `except ValueError: {}`).
    pub fn parse_obj(text: &str) -> J {
        match serde_json::from_str::<J>(text) {
            Ok(v @ J::Obj(_)) => v,
            _ => J::Obj(Vec::new()),
        }
    }

    /// `json.dumps(v, ensure_ascii=False, indent=1)` 과 같은 모양의 글.
    pub fn dump(&self) -> String {
        let mut buf = Vec::new();
        let fmt = serde_json::ser::PrettyFormatter::with_indent(b" ");
        let mut ser = serde_json::Serializer::with_formatter(&mut buf, fmt);
        if self.serialize(&mut ser).is_err() {
            return String::new();
        }
        String::from_utf8_lossy(&buf).into_owned()
    }
}

impl Serialize for J {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            J::Null => s.serialize_unit(),
            J::Bool(b) => s.serialize_bool(*b),
            J::Num(n) => n.serialize(s),
            J::Str(t) => s.serialize_str(t),
            J::Arr(items) => {
                let mut seq = s.serialize_seq(Some(items.len()))?;
                for it in items {
                    seq.serialize_element(it)?;
                }
                seq.end()
            }
            J::Obj(kv) => {
                let mut map = s.serialize_map(Some(kv.len()))?;
                for (k, v) in kv {
                    map.serialize_entry(k, v)?;
                }
                map.end()
            }
        }
    }
}

struct JVisitor;

impl<'de> Visitor<'de> for JVisitor {
    type Value = J;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("JSON 값")
    }
    fn visit_unit<E>(self) -> Result<J, E> {
        Ok(J::Null)
    }
    fn visit_none<E>(self) -> Result<J, E> {
        Ok(J::Null)
    }
    fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<J, D::Error> {
        J::deserialize(d)
    }
    fn visit_bool<E>(self, b: bool) -> Result<J, E> {
        Ok(J::Bool(b))
    }
    fn visit_i64<E>(self, n: i64) -> Result<J, E> {
        Ok(J::Num(n.into()))
    }
    fn visit_u64<E>(self, n: u64) -> Result<J, E> {
        Ok(J::Num(n.into()))
    }
    fn visit_f64<E>(self, n: f64) -> Result<J, E> {
        Ok(serde_json::Number::from_f64(n).map_or(J::Null, J::Num))
    }
    fn visit_str<E>(self, s: &str) -> Result<J, E> {
        Ok(J::Str(s.to_string()))
    }
    fn visit_string<E>(self, s: String) -> Result<J, E> {
        Ok(J::Str(s))
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<J, A::Error> {
        let mut out = Vec::new();
        while let Some(v) = seq.next_element::<J>()? {
            out.push(v);
        }
        Ok(J::Arr(out))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<J, A::Error> {
        let mut obj = J::Obj(Vec::new());
        while let Some((k, v)) = map.next_entry::<String, J>()? {
            obj.set(&k, v);
        }
        Ok(obj)
    }
}

impl<'de> Deserialize<'de> for J {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<J, D::Error> {
        d.deserialize_any(JVisitor)
    }
}
