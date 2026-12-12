//! 저장소가 실행기에 알려 주는 것(결정 40). 실행기는 저장소 안의 이 파일 한 곳만 안다:
//! [`PROJECT_TOML`]. 규칙 · 그래프 파일 자리와 저장소 이름은 거기서 읽고, 모듈 · 패키지 · 화면 폴더는 감지한다.
//! 파일이 없으면 실행기 기본값(규칙 `workflow/architecture.toml`, 그래프 `workflow/graph.toml`)으로 본다.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

/// 실행기와 저장소 사이의 약속 파일(저장소 루트 기준).
pub const PROJECT_TOML: &str = "workflow/project.toml";

/// 워크스페이스에서 모듈을 하나도 감지하지 못했을 때의 실행기 기본값(Cargo 워크스페이스의 흔한 자리).
/// 판단 순서는 저장소(감지) → 공식 권장 → 실행기 기본값이다.
pub const DEFAULT_PARENT: &str = "crates";

/// 화면 프로젝트를 감지하지 못했을 때 모듈 안 화면 폴더 기본 이름.
pub const DEFAULT_WEB: &str = "web";

/// 약속 파일이 없을 때의 규칙 · 그래프 파일 자리(실행기 기본값).
pub const DEFAULT_RULES: &str = "workflow/architecture.toml";
/// 그래프 파일 기본 자리.
pub const DEFAULT_GRAPH: &str = "workflow/graph.toml";

#[derive(Debug, Clone, Deserialize)]
struct File {
    #[serde(default)]
    project: Section,
    #[serde(default)]
    check: Vec<RepoCheck>,
    #[serde(default)]
    gate: GateSection,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct GateSection {
    heavy_branches: Option<Vec<String>>,
}

/// `[gate] heavy_branches`가 없을 때 무겁게 검사하는 가지.
pub const DEFAULT_HEAVY: [&str; 1] = ["main"];

/// 가지 이름이 무거운 가지 목록에 드는가. 목록 항목은 이름 그대로이거나 `release/*`처럼 끝이 `*`인 앞머리다.
#[must_use]
pub fn heavy_branch(list: &[String], branch: &str) -> bool {
    list.iter().any(|p| p.strip_suffix('*').map_or(p == branch, |pre| branch.starts_with(pre)))
}

/// 저장소가 더하는 검사(`[[check]]`): 실행기는 이름 · 명령 · 입력만 안다. 입력이 바뀌었거나 전체 검사일 때만 돌고,
/// 같은 입력으로 통과했으면 캐시로 건너뛴다. 제품 릴리스 · 설치 스크립트 시험처럼 저장소의 일이 여기로 온다.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RepoCheck {
    /// 알림 이름(예: "11 설치 스크립트 시험").
    pub name: String,
    /// 저장소 루트에서 부르는 명령과 인자.
    pub run: Vec<String>,
    /// 입력 파일 · 폴더(저장소 루트 기준). 이 중 하나가 바뀌면 돈다.
    pub inputs: Vec<String>,
    /// 실패했을 때 고치는 법.
    #[serde(default)]
    pub fix: Option<String>,
}

impl RepoCheck {
    /// 저장소 기준 경로 `f`가 이 검사의 입력인가(파일이 같거나 입력 폴더 아래).
    #[must_use]
    pub fn reads(&self, f: &str) -> bool {
        self.inputs.iter().any(|i| {
            let i = i.trim_end_matches('/');
            f == i || f.strip_prefix(i).is_some_and(|r| r.starts_with('/'))
        })
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
struct Section {
    name: Option<String>,
    rules: Option<String>,
    graph: Option<String>,
}

/// 감지한 모듈 하나.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Module {
    /// 저장소 루트 기준 폴더(`/` 구분).
    pub dir: String,
    /// cargo 패키지 이름.
    pub package: String,
}

/// 저장소 선언 + 감지 결과.
#[derive(Debug, Clone)]
pub struct Project {
    /// 알림 머리말에 쓰는 저장소 이름.
    pub name: String,
    /// 아키텍처 · 컨벤션 규칙 파일.
    pub rules: String,
    /// 모듈 순서 · 한도 파일.
    pub graph: String,
    /// 모듈 이름(폴더 이름) → 모듈.
    pub modules: BTreeMap<String, Module>,
    /// 저장소가 더하는 검사.
    pub checks: Vec<RepoCheck>,
    /// push 전 관문이 무겁게(시험 · e2e 포함) 검사하는 원격 가지(`[gate] heavy_branches`).
    pub heavy_branches: Vec<String>,
}

impl Project {
    /// 저장소 루트에서 읽고 감지한다. 약속 파일이 깨졌으면 기본값으로 보고, 모듈은 늘 감지한다.
    #[must_use]
    pub fn load(root: &Path) -> Self {
        let f = std::fs::read_to_string(root.join(PROJECT_TOML)).ok().and_then(|t| toml::from_str::<File>(&t).ok());
        let (s, checks, gate) = f.map_or_else(Default::default, |f| (f.project, f.check, f.gate));
        let heavy_branches =
            gate.heavy_branches.unwrap_or_else(|| DEFAULT_HEAVY.iter().map(|b| (*b).to_string()).collect());
        Self {
            heavy_branches,
            name: s.name.unwrap_or_else(|| "저장소".into()),
            rules: s.rules.unwrap_or_else(|| DEFAULT_RULES.into()),
            graph: s.graph.unwrap_or_else(|| DEFAULT_GRAPH.into()),
            modules: detect_modules(root),
            checks,
        }
    }
}

/// 루트마다 한 번만 읽는다(한 명령 안에서 저장소 구조는 바뀌지 않는다).
#[must_use]
pub fn of(root: &Path) -> std::sync::Arc<Project> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<std::path::PathBuf, Arc<Project>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut c = cache.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    c.entry(root.to_path_buf()).or_insert_with(|| Arc::new(Project::load(root))).clone()
}

impl Project {
    /// 모듈 → 폴더. 아직 없는 모듈은 감지한 모듈들과 같은 부모 폴더 아래로 본다.
    #[must_use]
    pub fn module_dir(&self, m: &str) -> String {
        if let Some(x) = self.modules.get(m) {
            return x.dir.clone();
        }
        self.parent().map_or_else(|| m.to_string(), |p| format!("{p}/{m}"))
    }

    /// 모듈 → cargo 패키지 이름(감지 못 하면 모듈 이름).
    #[must_use]
    pub fn package(&self, m: &str) -> String {
        self.modules.get(m).map_or_else(|| m.to_string(), |x| x.package.clone())
    }

    /// 모듈들이 모인 부모 폴더(감지한 첫 모듈 기준). 감지한 모듈이 없으면 실행기 기본값 [`DEFAULT_PARENT`].
    #[must_use]
    pub fn parent(&self) -> Option<&str> {
        match self.modules.values().next() {
            Some(x) => x.dir.rsplit_once('/').map(|(p, _)| p),
            None => Some(DEFAULT_PARENT),
        }
    }

    /// 저장소 경로 → (모듈, 모듈 안 경로). 지운 · 아직 없는 모듈도 부모 폴더 아래이면 그 이름으로 가른다.
    #[must_use]
    pub fn split(&self, path: &str) -> Option<(String, String)> {
        let p = path.replace('\\', "/");
        for (k, x) in &self.modules {
            if let Some(r) = p.strip_prefix(&format!("{}/", x.dir)) {
                return Some((k.clone(), r.to_string()));
            }
        }
        let r = p.strip_prefix(&format!("{}/", self.parent()?))?;
        let (c, rest) = r.split_once('/')?;
        Some((c.to_string(), rest.to_string()))
    }

    /// 모듈의 화면 프로젝트: 모듈 폴더 바로 아래 `package.json`이 있는 폴더(이름순 처음).
    #[must_use]
    pub fn web_dir(&self, root: &Path, m: &str) -> Option<String> {
        let base = self.module_dir(m);
        let mut hits: Vec<String> = std::fs::read_dir(root.join(&base))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_name() != "node_modules" && e.path().join("package.json").is_file())
            .map(|e| format!("{base}/{}", e.file_name().to_string_lossy()))
            .collect();
        hits.sort();
        hits.into_iter().next()
    }
}

/// 루트 `Cargo.toml`의 `[workspace] members`(글자 그대로 또는 `폴더/*`)가 가리키는 패키지 폴더.
fn detect_modules(root: &Path) -> BTreeMap<String, Module> {
    let mut out = BTreeMap::new();
    let Ok(text) = std::fs::read_to_string(root.join("Cargo.toml")) else { return out };
    let Ok(v) = toml::from_str::<toml::Value>(&text) else { return out };
    let list = |k: &str| -> Vec<String> {
        v.get("workspace")
            .and_then(|w| w.get(k))
            .and_then(toml::Value::as_array)
            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
            .unwrap_or_default()
    };
    let exclude = list("exclude");
    for pat in list("members") {
        for dir in expand(root, &pat) {
            if exclude.contains(&dir) {
                continue;
            }
            let Some(package) = package_name(&root.join(&dir).join("Cargo.toml")) else { continue };
            let name = dir.rsplit('/').next().unwrap_or(&dir).to_string();
            out.insert(name, Module { dir, package });
        }
    }
    out
}

fn expand(root: &Path, pat: &str) -> Vec<String> {
    let pat = pat.trim_end_matches('/');
    let Some(base) = pat.strip_suffix("/*") else { return vec![pat.to_string()] };
    let mut dirs: Vec<String> = std::fs::read_dir(root.join(base))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| format!("{base}/{}", e.file_name().to_string_lossy()))
        .collect();
    dirs.sort();
    dirs
}

fn package_name(manifest: &Path) -> Option<String> {
    let text = std::fs::read_to_string(manifest).ok()?;
    let v = toml::from_str::<toml::Value>(&text).ok()?;
    v.get("package")?.get("name")?.as_str().map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::Project;

    fn put(root: &std::path::Path, rel: &str, s: &str) {
        let p = root.join(rel);
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).ok();
        }
        std::fs::write(p, s).ok();
    }

    #[test]
    fn detects_members_and_reads_declaration() {
        let Ok(t) = crate::core::util::TempDir::new("pi-project") else { return };
        let r = t.path();
        put(r, "Cargo.toml", "[workspace]\nmembers = [\"libs/*\", \"app\"]\nexclude = [\"libs/old\"]\n");
        put(r, "libs/a/Cargo.toml", "[package]\nname = \"x-a\"\n");
        put(r, "libs/old/Cargo.toml", "[package]\nname = \"x-old\"\n");
        put(r, "app/Cargo.toml", "[package]\nname = \"the-app\"\n");
        put(r, "workflow/project.toml", "[project]\nname = \"보기\"\nrules = \"r.toml\"\n");
        let p = Project::load(r);
        assert_eq!(p.name, "보기");
        assert_eq!(p.rules, "r.toml");
        assert_eq!(p.graph, "workflow/graph.toml");
        let got: Vec<(String, String, String)> =
            p.modules.iter().map(|(k, m)| (k.clone(), m.dir.clone(), m.package.clone())).collect();
        assert_eq!(
            got,
            vec![("a".into(), "libs/a".into(), "x-a".into()), ("app".into(), "app".into(), "the-app".into()),]
        );
        assert_eq!(p.heavy_branches, vec!["main".to_string()], "선언이 없으면 main만 무겁게");
        put(r, "workflow/project.toml", "[gate]\nheavy_branches = [\"develop\", \"release/*\"]\n");
        assert_eq!(Project::load(r).heavy_branches, vec!["develop".to_string(), "release/*".to_string()]);
    }

    #[test]
    fn heavy_branch_matches_name_or_prefix() {
        let l: Vec<String> = ["main", "stage", "release/*"].iter().map(|s| (*s).to_string()).collect();
        assert!(super::heavy_branch(&l, "main"));
        assert!(super::heavy_branch(&l, "release/1.2"));
        assert!(!super::heavy_branch(&l, "mainline"));
        assert!(!super::heavy_branch(&l, "feat/x"));
        assert!(!super::heavy_branch(&[], "main"));
    }
}
