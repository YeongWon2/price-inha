//! 순서를 지키는 JSON 값. 상태 파일(.pipeline/state.json)을 옛 실행기(파이썬 `json.dumps(…, ensure_ascii=False,
//! indent=2)`)와 글자 하나까지 같게 읽고 쓴다: 키는 들어온 차례대로, 있던 키를 고치면 그 자리, 새 키는 끝에 붙는다.

use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use std::fmt;

/// JSON 값 하나.
#[derive(Clone, Debug, PartialEq)]
pub enum J {
    /// null
    Null,
    /// true · false
    Bool(bool),
    /// 수
    Num(serde_json::Number),
    /// 글
    Str(String),
    /// 배열
    Arr(Vec<J>),
    /// 객체(키 차례를 지킨다)
    Obj(Vec<(String, J)>),
}

impl J {
    /// 빈 객체.
    pub fn obj() -> J {
        J::Obj(Vec::new())
    }

    /// 정수 값.
    pub fn int(n: i64) -> J {
        J::Num(serde_json::Number::from(n))
    }

    /// 글 값.
    pub fn s(v: &str) -> J {
        J::Str(v.to_string())
    }

    /// 객체의 키 값(없거나 객체가 아니면 None).
    pub fn get(&self, key: &str) -> Option<&J> {
        match self {
            J::Obj(kv) => kv.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// 객체의 키 값을 고쳐 쓸 수 있게.
    pub fn get_mut(&mut self, key: &str) -> Option<&mut J> {
        match self {
            J::Obj(kv) => kv.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// 키에 값을 둔다(있으면 그 자리, 없으면 끝에). 파이썬 `d[k] = v`와 같다.
    pub fn set(&mut self, key: &str, val: J) {
        if let J::Obj(kv) = self {
            match kv.iter_mut().find(|(k, _)| k == key) {
                Some(slot) => slot.1 = val,
                None => kv.push((key.to_string(), val)),
            }
        }
    }

    /// 키를 뺀다. 파이썬 `d.pop(k, None)`.
    pub fn remove(&mut self, key: &str) {
        if let J::Obj(kv) = self {
            kv.retain(|(k, _)| k != key);
        }
    }

    /// 글이면 그 글.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            J::Str(v) => Some(v),
            _ => None,
        }
    }

    /// 정수면 그 수.
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            J::Num(n) => n.as_i64(),
            _ => None,
        }
    }

    /// 파이썬의 참 · 거짓 판단(빈 글 · 0 · 빈 목록 · null 은 거짓).
    pub fn truthy(&self) -> bool {
        match self {
            J::Null => false,
            J::Bool(b) => *b,
            J::Num(n) => n.as_f64().is_some_and(|f| f != 0.0),
            J::Str(v) => !v.is_empty(),
            J::Arr(v) => !v.is_empty(),
            J::Obj(v) => !v.is_empty(),
        }
    }

    /// 파이썬 `str(값)`에 가까운 글(글은 그대로).
    pub fn show(&self) -> String {
        match self {
            J::Str(v) => v.clone(),
            J::Null => "None".to_string(),
            J::Bool(true) => "True".to_string(),
            J::Bool(false) => "False".to_string(),
            J::Num(n) => n.to_string(),
            other => dump(other, None),
        }
    }
}

/// 글을 읽는다.
pub fn parse(text: &str) -> Result<J, String> {
    serde_json::from_str::<J>(text).map_err(|e| e.to_string())
}

/// 파이썬 `json.dumps(v, ensure_ascii=False, indent=n)` 과 같은 글. `indent` 가 None 이면 한 줄(", " · ": ").
pub fn dump(v: &J, indent: Option<usize>) -> String {
    let mut out = String::new();
    write(&mut out, v, indent, 0);
    out
}

fn newline(out: &mut String, indent: Option<usize>, depth: usize) {
    if let Some(n) = indent {
        out.push('\n');
        out.push_str(&" ".repeat(n * depth));
    }
}

fn write(out: &mut String, v: &J, indent: Option<usize>, depth: usize) {
    let sep = if indent.is_some() { "," } else { ", " };
    match v {
        J::Null => out.push_str("null"),
        J::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        J::Num(n) => out.push_str(&n.to_string()),
        J::Str(s) => quote(out, s),
        J::Arr(items) if items.is_empty() => out.push_str("[]"),
        J::Obj(kv) if kv.is_empty() => out.push_str("{}"),
        J::Arr(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(sep);
                }
                newline(out, indent, depth + 1);
                write(out, item, indent, depth + 1);
            }
            newline(out, indent, depth);
            out.push(']');
        }
        J::Obj(kv) => {
            out.push('{');
            for (i, (k, item)) in kv.iter().enumerate() {
                if i > 0 {
                    out.push_str(sep);
                }
                newline(out, indent, depth + 1);
                quote(out, k);
                out.push_str(": ");
                write(out, item, indent, depth + 1);
            }
            newline(out, indent, depth);
            out.push('}');
        }
    }
}

fn quote(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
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
    fn visit_bool<E>(self, v: bool) -> Result<J, E> {
        Ok(J::Bool(v))
    }
    fn visit_i64<E>(self, v: i64) -> Result<J, E> {
        Ok(J::Num(v.into()))
    }
    fn visit_u64<E>(self, v: u64) -> Result<J, E> {
        Ok(J::Num(v.into()))
    }
    fn visit_f64<E>(self, v: f64) -> Result<J, E> {
        Ok(serde_json::Number::from_f64(v).map_or(J::Null, J::Num))
    }
    fn visit_str<E>(self, v: &str) -> Result<J, E> {
        Ok(J::Str(v.to_string()))
    }
    fn visit_string<E>(self, v: String) -> Result<J, E> {
        Ok(J::Str(v))
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<J, A::Error> {
        let mut items = Vec::new();
        while let Some(item) = seq.next_element::<J>()? {
            items.push(item);
        }
        Ok(J::Arr(items))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<J, A::Error> {
        let mut obj = J::obj();
        while let Some((k, v)) = map.next_entry::<String, J>()? {
            obj.set(&k, v); // 같은 키가 또 오면 파이썬처럼 첫 자리에 마지막 값
        }
        Ok(obj)
    }
}

impl<'de> Deserialize<'de> for J {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<J, D::Error> {
        d.deserialize_any(JVisitor)
    }
}
