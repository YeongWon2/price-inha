//! 설정 읽기와 크레이트 그래프. `core`만 쓴다(PD8).
//!
//! 모듈 목록과 순서는 `docs/dev/graph.toml`에서 읽는다(PD17 — `lib.sh`의 `ALL_MODULES` 문자열 파싱을 없앰).

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::core::{Repo, util};

/// `docs/dev/graph.toml`.
#[derive(Debug, Clone, Deserialize)]
pub struct Graph {
    #[serde(default = "three")]
    pub max_same_failure: u32,
    #[serde(default = "two")]
    pub escalate_model_at: u32,
    #[serde(default = "two")]
    pub max_review_rounds: u32,
    /// 동시에 도는 에이전트 수(PD50 — 차례로 돈다).
    #[serde(default = "one")]
    pub max_agents: u32,
    #[serde(default)]
    pub outside_graph: Vec<String>,
    /// 파일에 적힌 순서를 지키려고 따로 읽는다(`order`).
    #[serde(default)]
    pub modules: BTreeMap<String, ModuleSpec>,
    #[serde(default)]
    pub nodes: BTreeMap<String, Node>,
    #[serde(skip)]
    pub order: Vec<String>,
}

const fn three() -> u32 {
    3
}
const fn one() -> u32 {
    1
}
const fn two() -> u32 {
    2
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModuleSpec {
    #[serde(default)]
    pub needs: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Node {
    #[serde(default)]
    pub prompt: String,
    #[serde(default)]
    pub writes: Vec<String>,
}

impl Graph {
    pub fn load(repo: &Repo) -> Result<Self, String> {
        let text = util::read(&repo.path("docs/dev/graph.toml"))?;
        Self::parse(&text)
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let mut g: Self = toml::from_str(text).map_err(|e| format!("graph.toml: {e}"))?;
        g.order = text
            .lines()
            .filter_map(|l| l.trim().strip_prefix("[modules.")?.strip_suffix(']'))
            .map(str::to_string)
            .collect();
        Ok(g)
    }
}

/// 돈 · 안전 크레이트. 이것이나 이것이 기대는 크레이트의 코드가 바뀌면 이 크레이트의 시험은 늘 돌고,
/// 흔들림 다시 돌리기로 통과시키지 않는다(2026-11-28 사용자 요청 · 보안 검토 3).
pub const RISK: [&str; 7] = ["store", "rules", "approval", "exec", "paper", "gate", "secrets"];

/// 모듈 → 폴더(`crates/<모듈>`).
#[must_use]
pub fn module_dir(m: &str) -> String {
    format!("crates/{m}")
}

/// 모듈 → cargo 패키지 이름(server는 price-inha).
#[must_use]
pub fn package(m: &str) -> String {
    if m == "server" { "price-inha".into() } else { format!("pi-{m}") }
}

/// 크레이트가 이미 있는 모듈만, 그래프 순서로(옛 `MODULES`).
#[must_use]
pub fn existing(repo: &Repo, g: &Graph) -> Vec<String> {
    g.order.iter().filter(|m| repo.path(&format!("{}/Cargo.toml", module_dir(m))).is_file()).cloned().collect()
}

/// 모듈의 화면 프로젝트(`crates/<모듈>/web`, package.json이 있을 때).
#[must_use]
pub fn web_dir(repo: &Repo, m: &str) -> Option<String> {
    let d = format!("{}/web", module_dir(m));
    repo.path(&format!("{d}/package.json")).is_file().then_some(d)
}

#[cfg(test)]
mod tests {
    use super::{Graph, package};

    #[test]
    fn graph_keeps_file_order() {
        let g = Graph::parse("[modules.b]\nneeds=[]\n[modules.a]\nneeds=[\"b\"]\n").ok();
        assert_eq!(g.map(|g| g.order), Some(vec!["b".to_string(), "a".to_string()]));
    }

    #[test]
    fn packages() {
        assert_eq!(package("server"), "price-inha");
        assert_eq!(package("store"), "pi-store");
    }
}
