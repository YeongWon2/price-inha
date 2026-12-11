//! 영향 범위 계획(`affected --plan`의 출력 `이름=값` 줄, 값은 셸 따옴표)을 읽는다.

use std::collections::HashMap;

/// 계획의 값들. 없는 이름은 빈 글자.
#[derive(Debug, Default, Clone)]
pub struct Plan {
    vals: HashMap<String, String>,
}

impl Plan {
    /// `affected --plan` 출력을 읽는다. `이름=값` 이 아닌 줄은 넘어간다.
    pub fn parse(text: &str) -> Plan {
        let mut vals = HashMap::new();
        let chars: Vec<char> = text.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            if i >= chars.len() || chars[i] != '=' || i == start {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
                continue;
            }
            let key: String = chars[start..i].iter().collect();
            i += 1;
            let (val, next) = shell_word(&chars, i);
            vals.insert(key, val);
            i = next;
        }
        Plan { vals }
    }

    /// 값(없으면 빈 글자).
    pub fn get(&self, key: &str) -> String {
        self.vals.get(key).cloned().unwrap_or_default()
    }

    /// 값을 바꾼다.
    pub fn set(&mut self, key: &str, val: &str) {
        self.vals.insert(key.to_string(), val.to_string());
    }

    /// 빈칸으로 나눈 목록.
    pub fn list(&self, key: &str) -> Vec<String> {
        words(&self.get(key))
    }
}

/// 빈칸으로 나눈 낱말들.
pub fn words(s: &str) -> Vec<String> {
    s.split_whitespace().map(str::to_string).collect()
}

/// 셸 낱말 하나: 따옴표 없는 글자, '…', "…" 를 이어 붙인다. 빈칸 · 줄바꿈에서 끝난다.
fn shell_word(chars: &[char], mut i: usize) -> (String, usize) {
    let mut out = String::new();
    while i < chars.len() {
        match chars[i] {
            '\'' => {
                i += 1;
                while i < chars.len() && chars[i] != '\'' {
                    out.push(chars[i]);
                    i += 1;
                }
                i += 1;
            }
            '"' => {
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    if chars[i] == '\\' && i + 1 < chars.len() && "\"\\$`".contains(chars[i + 1]) {
                        i += 1;
                    }
                    out.push(chars[i]);
                    i += 1;
                }
                i += 1;
            }
            '\\' if i + 1 < chars.len() => {
                out.push(chars[i + 1]);
                i += 2;
            }
            c if c.is_whitespace() => break,
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    (out, i)
}
