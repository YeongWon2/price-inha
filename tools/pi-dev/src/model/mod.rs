//! 설정 읽기와 크레이트 그래프. `core`만 쓴다(PD8).
//!
//! 모듈 목록 · 순서 · 돈 · 안전 모듈은 저장소의 그래프 파일(자리는 `core::project`, 결정 40)에서 읽는다.
//! 모듈 폴더 · 패키지 이름은 실행기가 감지한다(`Repo::module_dir` · `Repo::package`).

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::core::{Repo, util};

/// 저장소의 그래프 파일.
#[derive(Debug, Clone, Deserialize)]
pub struct Graph {
    /// 동시에 도는 에이전트 수(PD50 — 차례로 돈다).
    #[serde(default = "one")]
    pub max_agents: u32,
    /// `[modules.<이름>]` 순서(파일에 적힌 순서를 지키려고 글자에서 읽는다).
    #[serde(skip)]
    pub order: Vec<String>,
    /// 돈 · 안전 모듈(`risk = true`). 이것이나 이것이 기대는 모듈의 코드가 바뀌면 이 모듈의 시험은 늘 돌고,
    /// 흔들림 다시 돌리기로 통과시키지 않는다(2026-11-28 사용자 요청 · 보안 검토 3).
    #[serde(skip)]
    pub risk: Vec<String>,
    /// 모듈 → 폴더(실행기가 감지, `load`가 채운다). 비면 실행기 기본값 아래로 본다.
    #[serde(skip)]
    pub dirs: BTreeMap<String, String>,
    #[serde(default)]
    modules: BTreeMap<String, ModuleDecl>,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct ModuleDecl {
    #[serde(default)]
    risk: bool,
}

const fn one() -> u32 {
    1
}

impl Graph {
    pub fn load(repo: &Repo) -> Result<Self, String> {
        let text = util::read(&repo.path(&repo.graph_toml()))?;
        let mut g = Self::parse(&text)?;
        g.dirs = g.order.iter().map(|m| (m.clone(), repo.module_dir(m))).collect();
        Ok(g)
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let mut g: Self = toml::from_str(text).map_err(|e| format!("그래프 파일: {e}"))?;
        g.order = text
            .lines()
            .filter_map(|l| l.trim().strip_prefix("[modules.")?.strip_suffix(']'))
            .map(str::to_string)
            .collect();
        g.risk = g.order.iter().filter(|m| g.modules.get(*m).is_some_and(|d| d.risk)).cloned().collect();
        Ok(g)
    }

    /// 모듈 → 폴더.
    #[must_use]
    pub fn dir(&self, m: &str) -> String {
        self.dirs.get(m).cloned().unwrap_or_else(|| format!("{}/{m}", crate::core::project::DEFAULT_PARENT))
    }

    /// 저장소 경로 → (모듈, 모듈 안 나머지 경로). 그래프에 있는 모듈만.
    #[must_use]
    pub fn split<'a>(&self, p: &'a str) -> Option<(String, &'a str)> {
        self.order.iter().find_map(|m| {
            let d = self.dir(m);
            p.strip_prefix(d.as_str())?.strip_prefix('/').map(|t| (m.clone(), t))
        })
    }

    /// 돈 · 안전 모듈인가.
    #[must_use]
    pub fn is_risk(&self, m: &str) -> bool {
        self.risk.iter().any(|r| r == m)
    }
}

/// 크레이트가 이미 있는 모듈만, 그래프 순서로(옛 `MODULES`).
#[must_use]
pub fn existing(repo: &Repo, g: &Graph) -> Vec<String> {
    g.order.iter().filter(|m| repo.path(&format!("{}/Cargo.toml", repo.module_dir(m))).is_file()).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::Graph;

    #[test]
    fn graph_keeps_file_order() {
        let g = Graph::parse("[modules.b]\nneeds=[]\n[modules.a]\nneeds=[\"b\"]\n").ok();
        assert_eq!(g.map(|g| g.order), Some(vec!["b".to_string(), "a".to_string()]));
    }

    #[test]
    fn risk_modules_come_from_graph() {
        let g = Graph::parse("[modules.b]\nneeds=[]\nrisk = true\n[modules.a]\nneeds=[]\n").ok();
        assert_eq!(g.map(|g| g.risk), Some(vec!["b".to_string()]));
    }
}
