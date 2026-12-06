//! 명령 줄 인자. clap 없이 표준 라이브러리로(PD5).

/// 남은 인자 목록. 꺼내 쓰고 남은 것을 확인한다.
#[derive(Debug, Clone, Default)]
pub struct Args(Vec<String>);

impl Args {
    #[must_use]
    pub fn new(v: Vec<String>) -> Self {
        Self(v)
    }

    /// `--name`이 있으면 빼고 참.
    pub fn flag(&mut self, name: &str) -> bool {
        if let Some(i) = self.0.iter().position(|a| a == name) {
            self.0.remove(i);
            true
        } else {
            false
        }
    }

    /// `--name 값` 또는 `--name=값`. 이름은 있는데 값이 없으면 오류.
    pub fn value(&mut self, name: &str) -> Result<Option<String>, String> {
        let eq = format!("{name}=");
        if let Some(i) = self.0.iter().position(|a| a.starts_with(&eq)) {
            let v = self.0.remove(i);
            return Ok(Some(v[eq.len()..].to_string()));
        }
        let Some(i) = self.0.iter().position(|a| a == name) else { return Ok(None) };
        if i + 1 >= self.0.len() || self.0[i + 1].starts_with("--") {
            return Err(format!("{name} 다음에 값이 없다"));
        }
        self.0.remove(i);
        Ok(Some(self.0.remove(i)))
    }

    /// 같은 이름을 여러 번 받는다.
    pub fn values(&mut self, name: &str) -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        while let Some(v) = self.value(name)? {
            out.push(v);
        }
        Ok(out)
    }

    /// 맨 앞 하나를 꺼낸다.
    pub fn next(&mut self) -> Option<String> {
        if self.0.is_empty() { None } else { Some(self.0.remove(0)) }
    }

    /// 남은 것 전부(위치 인자). `-`로 시작하는 것이 남아 있으면 오류.
    pub fn rest(self) -> Result<Vec<String>, String> {
        if let Some(a) = self.0.iter().find(|a| a.starts_with('-') && a.len() > 1) {
            return Err(format!("모르는 선택: {a}"));
        }
        Ok(self.0)
    }

    /// 검사 없이 남은 것 전부.
    #[must_use]
    pub fn raw(self) -> Vec<String> {
        self.0
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::Args;

    fn a(v: &[&str]) -> Args {
        Args::new(v.iter().map(|s| (*s).to_string()).collect())
    }

    #[test]
    fn values_and_flags() {
        let mut x = a(&["--base", "HEAD~1", "--full", "--focus=store,gate", "store"]);
        assert_eq!(x.value("--base"), Ok(Some("HEAD~1".into())));
        assert!(x.flag("--full"));
        assert_eq!(x.value("--focus"), Ok(Some("store,gate".into())));
        assert_eq!(x.rest(), Ok(vec!["store".to_string()]));
    }

    #[test]
    fn missing_value_and_unknown() {
        assert!(a(&["--base"]).value("--base").is_err());
        assert!(a(&["--what"]).rest().is_err());
    }
}
