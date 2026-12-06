//! 파일에 적힌 순서를 지키는 TOML 값. 옛 스크립트(파이썬 `tomllib`)는 표를 적힌 순서로 돌고, 그 순서가 출력 순서다.
//! `toml`은 `preserve_order` 없이 쓰므로 표 열쇠의 위치(span)로 순서를 되찾는다.

use toml::de::{DeTable, DeValue};

use super::py::repr_str;

/// TOML 값(표는 적힌 순서).
#[derive(Debug, Clone)]
pub enum V {
    Str(String),
    Int(i64),
    Float(f64),
    Bool(bool),
    Arr(Vec<V>),
    Tab(Vec<(String, V)>),
    Other(String),
}

/// TOML 글을 읽는다.
pub fn parse(text: &str) -> Result<V, String> {
    let t = DeTable::parse(text).map_err(|e| e.to_string())?;
    Ok(table(t.get_ref()))
}

fn table(t: &DeTable<'_>) -> V {
    let mut items: Vec<(usize, String, V)> = t
        .iter()
        .map(|(k, v)| (k.span().start, k.get_ref().to_string(), value(v.get_ref())))
        .collect();
    items.sort_by_key(|(at, _, _)| *at);
    V::Tab(items.into_iter().map(|(_, k, v)| (k, v)).collect())
}

fn value(v: &DeValue<'_>) -> V {
    match v {
        DeValue::String(s) => V::Str(s.to_string()),
        DeValue::Integer(i) => i64::from_str_radix(i.as_str(), i.radix())
            .map_or_else(|_| V::Other(i.to_string()), V::Int),
        DeValue::Float(f) => f
            .as_str()
            .parse::<f64>()
            .map_or_else(|_| V::Other(f.to_string()), V::Float),
        DeValue::Boolean(b) => V::Bool(*b),
        DeValue::Datetime(d) => V::Other(d.to_string()),
        DeValue::Array(a) => V::Arr(a.iter().map(|x| value(x.get_ref())).collect()),
        DeValue::Table(t) => table(t),
    }
}

const EMPTY: &[V] = &[];

impl V {
    /// 표의 열쇠(`dict.get`).
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&V> {
        match self {
            V::Tab(t) => t.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// 필수 열쇠(`dict[key]`).
    pub fn need(&self, key: &str) -> Result<&V, String> {
        self.get(key)
            .ok_or_else(|| format!("architecture.toml: `{key}` 열쇠가 없다"))
    }

    /// 표의 (열쇠, 값) — 표가 아니면 빈 목록.
    #[must_use]
    pub fn entries(&self) -> &[(String, V)] {
        match self {
            V::Tab(t) => t,
            _ => &[],
        }
    }

    /// 배열의 원소 — 배열이 아니면 빈 목록.
    #[must_use]
    pub fn items(&self) -> &[V] {
        match self {
            V::Arr(a) => a,
            _ => EMPTY,
        }
    }

    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            V::Str(s) => Some(s),
            _ => None,
        }
    }

    /// 파이썬 참 · 거짓.
    #[must_use]
    pub fn truthy(&self) -> bool {
        match self {
            V::Str(s) | V::Other(s) => !s.is_empty(),
            V::Int(i) => *i != 0,
            V::Float(f) => *f != 0.0,
            V::Bool(b) => *b,
            V::Arr(a) => !a.is_empty(),
            V::Tab(t) => !t.is_empty(),
        }
    }

    /// 파이썬 `x in v`(목록은 원소, 글은 부분 글, 표는 열쇠).
    #[must_use]
    pub fn contains(&self, x: &str) -> bool {
        match self {
            V::Arr(a) => a.iter().any(|e| e.as_str() == Some(x)),
            V::Str(s) => s.contains(x),
            V::Tab(t) => t.iter().any(|(k, _)| k == x),
            _ => false,
        }
    }

    /// 파이썬 `str(v)`(f-string 안).
    #[must_use]
    pub fn py_str(&self) -> String {
        match self {
            V::Str(s) | V::Other(s) => s.clone(),
            _ => self.py_repr(),
        }
    }

    /// 파이썬 `repr(v)`.
    #[must_use]
    pub fn py_repr(&self) -> String {
        match self {
            V::Str(s) => repr_str(s),
            V::Other(s) => s.clone(),
            V::Int(i) => i.to_string(),
            V::Float(f) if f.is_finite() && f.fract() == 0.0 && f.abs() < 1e16 => format!("{f:.1}"),
            V::Float(f) => f.to_string(),
            V::Bool(b) => if *b { "True" } else { "False" }.to_string(),
            V::Arr(a) => format!(
                "[{}]",
                a.iter().map(V::py_repr).collect::<Vec<_>>().join(", ")
            ),
            V::Tab(t) => {
                let parts: Vec<String> = t
                    .iter()
                    .map(|(k, v)| format!("{}: {}", repr_str(k), v.py_repr()))
                    .collect();
                format!("{{{}}}", parts.join(", "))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{V, parse};

    #[test]
    fn keeps_file_order() -> Result<(), String> {
        let v = parse("[z]\na = 1\n[a.y]\nq = [\"x\", 'y']\n[a.b]\n[m]\nk = true\n")?;
        let keys: Vec<&str> = v.entries().iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, vec!["z", "a", "m"]);
        let a = v.need("a")?;
        let sub: Vec<&str> = a.entries().iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(sub, vec!["y", "b"]);
        assert_eq!(a.need("y")?.need("q")?.py_str(), "['x', 'y']");
        assert!(matches!(v.need("z")?.need("a")?, V::Int(1)));
        Ok(())
    }
}
