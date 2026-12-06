//! 대조 노드 R(QMIT 결정 1) · 동작 잠금(결정 2) · 모델 승급(결정 3) · 묶음 관문 · 잠금 · 문서 정리 tidy.

use serde_json::Value;

use crate::Fx;
use crate::graph::{pl, set_state, state, todo_lib};

const BRIEF: &str = "docs/dev/modules/store.md";

fn reopened(f: &Fx) {
    pl(f, &["reopen", "store", "자체 시험"]);
    pl(f, &["start", "R", "store"]);
}

fn table(f: &Fx, rows: &[(&str, &str, &str)]) {
    let body: Vec<String> = rows.iter().map(|(p, v, w)| format!("| {p} | {v} | {w} |")).collect();
    f.append(BRIEF, &format!("### 대조\n\n| 시험 · 문서 경로 | 판정 | 근거 |\n|---|---|---|\n{}", body.join("\n")));
}

fn to_n1(f: &Fx, rows: &[(&str, &str, &str)]) {
    reopened(f);
    table(f, rows);
    pl(f, &["gate", "GR", "store"]);
    pl(f, &["start", "N1", "store"]);
    todo_lib(f);
}

fn gr(f: &Fx) -> (i32, String) {
    pl(f, &["gate", "GR", "store"])
}

fn g1(f: &Fx) -> (i32, String) {
    pl(f, &["gate", "G1", "store"])
}

pub fn cases(fx: &Fx) {
    let ids = crate::required_ids("store").join(", ");
    let again = format!("// 검증: {ids}\n#[test]\nfn adds_again() {{\n    assert_eq!(pi_store::add(1, 2), 3);\n}}\n");
    fx.case(
        "대조: 다시 연 모듈은 R 없이 N1 을 시작할 수 없다",
        |f| {
            pl(f, &["reopen", "store", "자체 시험"]);
        },
        |f| pl(f, &["start", "N1", "store"]),
        &["먼저 R(대조)"],
        true,
    );
    fx.case("대조: 대조 표가 없으면 GR 실패", reopened, gr, &["✗ 대조 표 없음"], true);
    fx.case(
        "대조: 지움 줄에 근거가 없으면 GR 실패",
        |f| {
            reopened(f);
            table(f, &[("`crates/store/tests/t.rs`", "지움", "낡아 보임")]);
        },
        gr,
        &["✗ 근거 없는 지움"],
        true,
    );
    fx.case(
        "대조: 지움 줄에 근거가 있으면 GR 통과하고 지시서를 커밋한다",
        |f| {
            reopened(f);
            table(
                f,
                &[
                    ("`crates/store/tests/t.rs`", "지움", "사용자 \"옛 시험은 버린다\""),
                    ("`docs/dev/modules/store.md`", "열어 둠", "물음"),
                ],
            );
        },
        |f| {
            let (c, out) = gr(f);
            (c, format!("{out}\n{}", f.git(&["log", "-1", "--format=%s"]).1))
        },
        &["GR 통과", "docs(store): 대조 표"],
        false,
    );
    fx.case(
        "대조: 머리와 표 사이에 설명 줄이 있어도 표를 읽는다(근거 없는 지움을 잡는다)",
        |f| {
            reopened(f);
            f.append(
                BRIEF,
                "### 대조\n\n이번 차수 설명 한 줄.\n\n| 시험 · 문서 경로 | 판정 | 근거 |\n|---|---|---|\n| `crates/store/tests/t.rs` | 지움 | 낡아 보임 |",
            );
        },
        gr,
        &["✗ 근거 없는 지움"],
        true,
    );
    fx.case(
        "대조: 표에 없는 시험 함수를 지우면 G1 실패",
        |f| {
            to_n1(f, &[("`crates/store/tests/t.rs`", "유지", "이번 차수와 무관")]);
            f.write("crates/store/tests/t.rs", &again);
        },
        g1,
        &["✗ 대조 표에 없는 시험을 지웠다"],
        true,
    );
    fx.case(
        "대조: 표의 지움에 있는 시험 파일만 지우면 G1 통과",
        |f| {
            to_n1(f, &[("`crates/store/tests/t.rs`", "지움", "QMIT 결정 1 자체 시험")]);
            f.rm("crates/store/tests/t.rs");
            f.write("crates/store/tests/t2.rs", &again);
        },
        g1,
        &["G1 통과"],
        false,
    );
    lock_mode(fx);
    batch(fx);
    tidy(fx);
}

/// 동작 잠금(결정 2) · 모델 승급(결정 3).
fn lock_mode(fx: &Fx) {
    let red_lock = |f: &Fx| f.pi(&["red", "store", "--lock"]);
    fx.case(
        "동작 잠금: 시험이 지금 구현에서 모두 통과하면 G1 통과",
        |_| {},
        red_lock,
        &["G1 통과: store (동작 잠금)"],
        false,
    );
    fx.case("동작 잠금: 지금 구현에서 실패하는 시험이 있으면 G1 실패", todo_lib, red_lock, &["✗ 동작 잠금인데"], true);
    fx.case(
        "동작 잠금: reopen --lock 이 상태에 남고 status 에 보인다",
        |f| {
            pl(f, &["reopen", "store", "--lock", "옮기기"]);
        },
        |f| pl(f, &["status"]),
        &["동작 잠금"],
        false,
    );
    fx.case(
        "승급: 같은 실패 2번이면 한 등급 위 모델로 다시 맡기라고 하고 상태에 남긴다",
        |f| {
            pl(f, &["start", "N1", "store"]);
            g1(f);
        },
        |f| {
            let (_, out) = g1(f);
            (0, format!("{out}\n{}", state(f, "store", "escalate_model")))
        },
        &["같은 실패 2번 — 이 노드를 한 등급 위 모델로", "true"],
        false,
    );
}

/// 묶음 관문 · 잠금(2026-11-28).
fn batch(fx: &Fx) {
    fx.case(
        "묶음 G2: verify 를 한 번 돌리고 모듈마다 나눠 기록 · 커밋한다",
        |f| {
            for m in ["store", "ai"] {
                pl(f, &["start", "N1", m]);
            }
            set_state(f, &[("store", &[("stage", "n2".into())]), ("ai", &[("stage", "n2".into())])]);
            f.append("crates/store/src/lib.rs", "/// 뺀다.\npub fn sub(a: i64, b: i64) -> i64 {\n    a - b\n}");
            f.replace("crates/ai/src/lib.rs", "a + b", "a - b");
        },
        |f| {
            let (_, out) = pl(f, &["gate-batch", "G2", "store", "ai"]);
            let s = f.git(&["log", "-1", "--format=%s"]).1;
            (0, format!("{out}\n{s}\n{} {}", state(f, "store", "stage"), state(f, "ai", "stage")))
        },
        &["✓ G2 store", "✗ G2 ai", "✗ 3 테스트: ai", "feat(store)", "green n2", "묶음 G2: 통과 1 / 2"],
        false,
    );
    fx.case(
        "잠금: 시험이 이미 커밋돼 있으면 빈 커밋 없이 태그만 옮긴다",
        |f| set_state(f, &[("store", &[("stage", "red_ok".into()), ("mode", "lock".into())])]),
        |f| {
            let n = f.git(&["rev-list", "--count", "HEAD"]).1;
            let (c, out) = pl(f, &["lock", "store"]);
            let same_n = f.git(&["rev-list", "--count", "HEAD"]).1 == n;
            let same_tag = f.git(&["rev-parse", "red/store"]).1 == f.git(&["rev-parse", "HEAD"]).1;
            (c, format!("{out}\n{}", if same_n && same_tag { "같다" } else { "다르다" }))
        },
        &["빈 커밋 없이 태그만", "잠갔다: red/store", "같다"],
        false,
    );
    fx.case(
        "잠금: G1 이 같은 트리를 확인했으면 잠글 때 red 를 다시 돌리지 않는다",
        |f| {
            todo_lib(f);
            f.git(&["tag", "-d", "red/store"]);
            pl(f, &["start", "N1", "store"]);
        },
        g1,
        &["다시 돌리지 않는다", "잠갔다: red/store"],
        false,
    );
}

const ROUNDS: &str = "## 98차 작업 (시험)\n\n옛 차수 본문 한 줄.\n\n### 대조\n\n| 시험 · 문서 경로 | 판정 | 근거 |\n|---|---|---|\n\
| `crates/store/tests/t.rs` | 유지 | 옛 |\n\n## 99차 작업 (시험)\n\n이번 차수 본문.\n\n### 대조\n\n\
| 시험 · 문서 경로 | 판정 | 근거 |\n|---|---|---|\n| `crates/store/tests/t.rs` | 유지 | 지금 |";

fn brief_rounds(f: &Fx) {
    f.append(BRIEF, ROUNDS);
    f.git(&["commit", "-qam", "차수 둘"]);
    set_state(f, &[("store", &[("stage", "reviewed".into())])]);
}

fn tidy_then_reopen(f: &Fx) {
    brief_rounds(f);
    pl(f, &["tidy", "store"]);
    reopened(f);
}

/// 문서 정리 tidy(2026-11-28).
fn tidy(fx: &Fx) {
    fx.case(
        "tidy: 옛 차수 절은 한 줄로, 지금 차수 · 상시 절은 그대로, 필수 번호 · 원본 근거 검사 통과",
        |f| {
            brief_rounds(f);
            pl(f, &["tidy", "store"]);
        },
        |f| {
            let text = f.read(BRIEF);
            let s = f.git(&["log", "-1", "--format=%s"]).1;
            let (c, out) = f.pi(&["verify", "store"]);
            (c, format!("{text}\n{s}\n{out}"))
        },
        &[
            "- 끝남: 옛 차수 본문 한 줄.",
            "이번 차수 본문.",
            "docs: 문서 정리",
            "✓ 5 필수 번호: store",
            "✓ 5b 원본 동작 근거: store",
            "G2 통과",
        ],
        false,
    );
    fx.case(
        "tidy: 다음 reopen 에서 새 대조 표 하나로 GR 통과",
        |f| {
            tidy_then_reopen(f);
            f.append(BRIEF, "## 100차 작업 (시험)\n\n새 차수.");
            table(f, &[("`crates/store/tests/t.rs`", "유지", "새")]);
        },
        gr,
        &["GR 통과"],
        false,
    );
    fx.case(
        "tidy 뒤에도 옛 표를 고치기만 하면 GR 실패",
        |f| {
            tidy_then_reopen(f);
            f.replace(BRIEF, "| 지금 |", "| 고침 |");
        },
        gr,
        &["✗ 대조 표 없음"],
        true,
    );
    fx.case(
        "tidy: 다시 연(대조 전) 모듈의 지시서는 줄이지 않는다",
        |f| {
            brief_rounds(f);
            pl(f, &["reopen", "store", "자체 시험"]);
        },
        |f| pl(f, &["tidy", "store"]),
        &["건너뜀: tidy store — 까닭(차수 진행 중"],
        false,
    );
    backlog(fx);
    fx.case(
        "tidy: reopen 뒤에 줄인 지시서가 합쳐져도 새 표 하나로 GR 통과",
        |f| {
            brief_rounds(f);
            reopened(f); // reopen_at = 줄이기 전 판
            set_state(f, &[("store", &[("stage", "reviewed".into()), ("reconcile", Value::Bool(false))])]);
            pl(f, &["tidy", "store"]); // 다른 곳에서 줄인 지시서가 합쳐진 것과 같다
            set_state(f, &[("store", &[("stage", "r".into()), ("reconcile", Value::Bool(true))])]);
            f.append(BRIEF, "## 100차 작업 (시험)\n\n새 차수.");
            table(f, &[("`crates/store/tests/t.rs`", "유지", "새")]);
        },
        gr,
        &["GR 통과"],
        false,
    );
}

const BACKLOG: &str = "# 남은 일\n\n## 묶음 A\n\n- [x] 끝남\n  - 끝난 일의 밑줄\n- [ ] 남음 하나\n\n## 묶음 B\n\n- [x] 다 끝남\n\n\
## 진행 기록 (어제)\n\n기록 글.\n- [ ] 남음 둘\n  - 남은 일의 밑줄\n";

/// backlog 정리는 `tidy --all`이 한다.
fn backlog(fx: &Fx) {
    let run = |f: &Fx| {
        let (c, out) = pl(f, &["tidy", "--all"]);
        (c, format!("{out}\n{}", f.read("docs/dev/backlog.md")))
    };
    fx.case(
        "tidy: backlog 의 끝난 줄 · 진행 기록 글은 지우고 남은 일(진행 기록 안의 것도)은 모두 둔다",
        |f| f.write("docs/dev/backlog.md", BACKLOG),
        run,
        &["- [ ] 남음 하나", "- [ ] 남음 둘", "  - 남은 일의 밑줄"],
        false,
    );
    fx.case(
        "tidy: backlog 의 끝난 줄 · 기록 글 · 남은 일 없는 절은 지운다",
        |f| f.write("docs/dev/backlog.md", BACKLOG),
        |f| {
            let (c, _) = pl(f, &["tidy", "--all"]);
            let t = f.read("docs/dev/backlog.md");
            let gone = ["끝남", "끝난 일", "묶음 B", "기록 글"].iter().all(|w| !t.contains(w));
            (c, if gone { "지움".into() } else { t })
        },
        &["지움"],
        false,
    );
}
