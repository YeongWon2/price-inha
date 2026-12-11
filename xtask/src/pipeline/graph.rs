//! 구현 그래프(docs/dev/graph.toml) 읽기. 모듈 차례는 파일에 적힌 차례 그대로다(`[modules.<이름>]` 머리 차례).

use regex::Regex;
use std::collections::HashMap;
use std::path::Path;

/// 노드 하나(R · N1 · N2 · N3).
pub struct Node {
    /// 프롬프트 틀 경로(저장소 뿌리 기준)
    pub prompt: String,
    /// 고칠 수 있는 곳의 틀
    pub writes: Vec<String>,
}

/// 그래프 전체.
pub struct Graph {
    /// (모듈, 먼저 green 이어야 하는 모듈들) — 파일 차례
    pub modules: Vec<(String, Vec<String>)>,
    /// 노드 이름 → 노드
    pub nodes: HashMap<String, Node>,
    /// 같은 실패가 이만큼이면 사람에게
    pub max_same_failure: i64,
    /// 같은 실패가 이만큼이면 모델 승급(없으면 max_same_failure)
    pub escalate_model_at: i64,
    /// 검토 되돌림 한도
    pub max_review_rounds: i64,
    /// 그래프 밖의 일이 쓰는 곳
    pub outside_graph: Vec<String>,
}

fn strings(v: Option<&toml::Value>) -> Vec<String> {
    v.and_then(|x| x.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

impl Graph {
    /// 뿌리 아래 docs/dev/graph.toml 을 읽는다.
    pub fn load(root: &Path) -> Result<Graph, String> {
        let path = root.join("docs/dev/graph.toml");
        let text = std::fs::read_to_string(&path)
            .map_err(|e| format!("{} 를 읽지 못했다: {e}", path.display()))?;
        let doc: toml::Table = toml::from_str(&text).map_err(|e| format!("graph.toml: {e}"))?;
        let empty = toml::Table::new();
        let mods = doc
            .get("modules")
            .and_then(|v| v.as_table())
            .unwrap_or(&empty);
        let head = Regex::new(r"(?m)^\s*\[\s*modules\.([A-Za-z0-9_-]+)\s*\]")
            .map_err(|e| e.to_string())?;
        let mut modules: Vec<(String, Vec<String>)> = Vec::new();
        for c in head.captures_iter(&text) {
            let name = c[1].to_string();
            if modules.iter().any(|(m, _)| *m == name) {
                continue;
            }
            let needs = strings(mods.get(&name).and_then(|t| t.get("needs")));
            modules.push((name, needs));
        }
        // 머리 줄로 찾지 못한 모듈(인라인 표 등)은 끝에 붙인다.
        for (name, t) in mods {
            if !modules.iter().any(|(m, _)| m == name) {
                modules.push((name.clone(), strings(t.get("needs"))));
            }
        }
        let mut nodes = HashMap::new();
        if let Some(ns) = doc.get("nodes").and_then(|v| v.as_table()) {
            for (name, t) in ns {
                let prompt = t
                    .get("prompt")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                nodes.insert(
                    name.clone(),
                    Node {
                        prompt,
                        writes: strings(t.get("writes")),
                    },
                );
            }
        }
        let int = |k: &str| doc.get(k).and_then(|v| v.as_integer());
        let max_same_failure =
            int("max_same_failure").ok_or("graph.toml: max_same_failure 없음")?;
        Ok(Graph {
            modules,
            nodes,
            max_same_failure,
            escalate_model_at: int("escalate_model_at").unwrap_or(max_same_failure),
            max_review_rounds: int("max_review_rounds")
                .ok_or("graph.toml: max_review_rounds 없음")?,
            outside_graph: strings(doc.get("outside_graph")),
        })
    }

    /// 그래프에 있는 모듈인가.
    pub fn has(&self, m: &str) -> bool {
        self.modules.iter().any(|(x, _)| x == m)
    }

    /// 모듈 이름들(차례대로).
    pub fn names(&self) -> Vec<String> {
        self.modules.iter().map(|(m, _)| m.clone()).collect()
    }

    /// 모듈의 needs.
    pub fn needs(&self, m: &str) -> &[String] {
        self.modules
            .iter()
            .find(|(x, _)| x == m)
            .map(|(_, n)| n.as_slice())
            .unwrap_or(&[])
    }
}
