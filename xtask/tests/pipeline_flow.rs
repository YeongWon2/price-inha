//! 그래프 실행기(`cargo xtask pipeline`) 시험 — 옛 selftest.py 의 "그래프 실행기" · "대조" · "승급" · "잠금" · "tidy" 부분.
//! red · verify 를 부르지 않는 흐름만 본다(그 둘은 각자의 시험이 본다). G1 의 결과에 기대지 않는 판정은 G1 으로도 본다.

mod pipeline_fixture;

use pipeline_fixture::Fx;
use serde_json::json;

const BRIEF: &str = "docs/dev/modules/store.md";

#[test]
fn 처음에는_앞_모듈이_안_끝난_노드를_시작할_수_없다() {
    let fx = Fx::new();
    let o = fx.pl(&["start", "N1", "gate"]);
    assert_eq!(o.code, 1);
    assert!(o.err.contains("아직"), "{}", o.err);
    let o = fx.pl(&["start", "N2", "store"]);
    assert!(o.code == 1 && o.err.contains("아직"));
    let o = fx.pl(&["next"]);
    assert_eq!(o.code, 0);
    for want in ["N1 store", "N1 secrets", "N1 ai", "N1 market"] {
        assert!(o.out.lines().any(|l| l == want), "{}", o.out);
    }
}

#[test]
fn 상태_파일은_옛_실행기와_같은_모양이다() {
    let fx = Fx::new();
    let o = fx.pl(&["start", "N1", "store"]);
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(
        o.out
            .contains("고칠 수 있는 곳: crates/store/**, Cargo.lock")
    );
    let text = fx.read(".pipeline/state.json");
    let head = fx.git(&["rev-parse", "HEAD"]);
    let want = format!(
        "{{\n  \"store\": {{\n    \"stage\": \"n1\",\n    \"fails\": 0,\n    \"last_fail\": \"\",\n    \"rounds\": 0,\n    \
         \"log\": [\n      \"N1 시작\"\n    ],\n    \"escalate_model\": false,\n    \"opened_at\": \"{head}\"\n  }},\n  \
         \"secrets\": {{\n    \"stage\": \"todo\",\n    \"fails\": 0,\n    \"last_fail\": \"\",\n    \"rounds\": 0,\n    \"log\": []\n  }},"
    );
    assert!(text.starts_with(&want), "{text}");
    assert!(text.ends_with("}") && !text.ends_with("\n"));
    // 압축된 옛 상태(셀프 시험의 json.dumps)도 읽고, 키 차례를 지킨다.
    fx.set_state("store", &[("zeta", json!(1))]);
    fx.pl(&["start", "N1", "ai"]);
    let text = fx.read(".pipeline/state.json");
    assert!(
        text.contains("\"opened_at\": \"") && text.contains("\"zeta\": 1\n  },"),
        "{text}"
    );
}

#[test]
fn 같은_실패가_되풀이되면_모델을_올리고_사람에게_넘긴다() {
    let fx = Fx::new();
    fx.reopened(false);
    let first = fx.pl(&["gate", "GR", "store"]);
    assert_eq!(first.code, 1);
    assert!(first.out.contains("✗ 대조 표 없음"));
    let second = fx.pl(&["gate", "GR", "store"]);
    assert!(
        second
            .out
            .contains("같은 실패 2번 — 이 노드를 한 등급 위 모델로"),
        "{}",
        second.out
    );
    assert_eq!(fx.state()["store"]["escalate_model"], json!(true));
    let third = fx.pl(&["gate", "GR", "store"]);
    assert!(third.out.contains("멈추고 사람에게 넘긴다"));
    let st = fx.pl(&["status"]);
    assert!(
        st.out.contains("사람에게 넘김 · 같은 실패 3번 · 모델 승급"),
        "{}",
        st.out
    );
    let o = fx.pl(&["start", "R", "store"]);
    assert!(o.err.contains("사람이 cargo xtask pipeline resume store"));
    let o = fx.pl(&["resume", "store"]);
    assert_eq!(o.out.trim(), "store: 할 일");
    assert_eq!(fx.state()["store"]["fails"], json!(0));
}

#[test]
fn 범위_검사는_조사_문서를_빼고_남의_모듈을_잡는다() {
    let fx = Fx::new();
    fx.pl(&["start", "N1", "store"]);
    fx.write("docs/research/x.md", "조사\n");
    fx.append("crates/store/src/lib.rs", "// 내 모듈");
    let o = fx.pl(&["scope"]);
    assert!(
        o.code == 0 && o.out.contains("모두 맡은 범위 안"),
        "{}",
        o.out
    );
    fx.append("crates/ai/src/lib.rs", "// 남의 모듈");
    let o = fx.pl(&["scope"]);
    assert_eq!(o.code, 1);
    assert!(
        o.out.contains("맡지 않은 곳") && o.out.contains("   crates/ai/src/lib.rs"),
        "{}",
        o.out
    );
}

#[test]
fn 다시_연_모듈은_대조부터_하고_대조_표의_형식을_본다() {
    let fx = Fx::new();
    fx.pl(&["reopen", "store", "자체 시험"]);
    let o = fx.pl(&["start", "N1", "store"]);
    assert!(o.err.contains("먼저 R(대조)"), "{}", o.err);
    fx.pl(&["start", "R", "store"]);
    fx.table(&[("`crates/store/tests/t.rs`", "지움", "낡아 보임")]);
    let o = fx.pl(&["gate", "GR", "store"]);
    assert!(
        o.code == 1 && o.out.contains("✗ 근거 없는 지움"),
        "{}",
        o.out
    );
    fx.write(
        BRIEF,
        &fx.read(BRIEF)
            .replace("| 지움 | 낡아 보임 |", "| 고쳐봄 | 낡아 보임 |"),
    );
    let o = fx.pl(&["gate", "GR", "store"]);
    assert!(
        o.out.contains("✗ 판정이 넷 가운데 하나가 아니다"),
        "{}",
        o.out
    );
    fx.write(
        BRIEF,
        &fx.read(BRIEF).replace(
            "| 고쳐봄 | 낡아 보임 |",
            "| 지움 | 사용자 \"옛 시험은 버린다\" |",
        ),
    );
    fx.append(BRIEF, "| `docs/dev/modules/store.md` | 열어 둠 | 물음 |");
    let o = fx.pl(&["gate", "GR", "store"]);
    assert_eq!(o.code, 0, "{}{}", o.out, o.err);
    assert!(o.out.contains("GR 통과: store (대조 1줄)"), "{}", o.out);
    assert!(
        fx.git(&["log", "-1", "--format=%s"])
            .starts_with("docs(store): 대조 표")
    );
    assert_eq!(fx.stage("store"), "r_ok");
}

#[test]
fn 머리와_표_사이의_설명_줄을_건너뛰고_표를_읽는다() {
    let fx = Fx::new();
    fx.reopened(false);
    fx.append(
        BRIEF,
        "### 대조\n\n이번 차수 설명 한 줄.\n\n| 시험 · 문서 경로 | 판정 | 근거 |\n|---|---|---|\n| `crates/store/tests/t.rs` | 지움 | 낡아 보임 |",
    );
    let o = fx.pl(&["gate", "GR", "store"]);
    assert!(o.out.contains("✗ 근거 없는 지움"), "{}", o.out);
}

#[test]
fn 대조_표에_없는_시험을_지우면_g1_이_잡는다() {
    let fx = Fx::new();
    fx.git(&["tag", "red/store"]);
    fx.reopened(false);
    fx.table(&[("`crates/store/tests/t.rs`", "유지", "이번 차수와 무관")]);
    assert_eq!(fx.pl(&["gate", "GR", "store"]).code, 0);
    fx.pl(&["start", "N1", "store"]);
    fx.write(
        "crates/store/tests/t.rs",
        "// 검증: S1\n#[test]\nfn adds() {}\n",
    );
    let o = fx.pl(&["gate", "G1", "store"]);
    assert_eq!(o.code, 1);
    assert!(
        o.out.contains("✗ 대조 표에 없는 시험을 지웠다") && o.out.contains("   adds_two"),
        "{}",
        o.out
    );
}

#[test]
fn 동작_잠금은_상태에_남고_status_에_보인다() {
    let fx = Fx::new();
    let o = fx.pl(&["reopen", "store", "--lock", "옮기기"]);
    assert!(o.out.contains("(R 대조부터 다시 · 동작 잠금)"));
    assert_eq!(fx.state()["store"]["mode"], json!("lock"));
    assert!(fx.pl(&["status"]).out.contains("동작 잠금 · 대조 먼저"));
    let o = fx.pl(&["start", "N2", "store", "--lock"]);
    assert!(
        o.code == 1 && o.err.contains("--lock 은 N1 에만 쓴다"),
        "{}",
        o.err
    );
}

#[test]
fn 같은_트리를_확인했으면_red_를_다시_돌리지_않고_잠근다() {
    let fx = Fx::new();
    fx.append("crates/store/tests/t.rs", "#[test]\nfn more() {}");
    let fp = xtask::pipeline::tree_fp(&fx.root(), &["crates", "Cargo.toml", "Cargo.lock"]);
    assert_eq!(fp.len(), 20);
    fx.set_state("store", &[("stage", json!("red_ok")), ("g1_fp", json!(fp))]);
    let o = fx.pl(&["lock", "store"]);
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(
        o.out.contains("다시 돌리지 않는다") && o.out.contains("잠갔다: red/store"),
        "{}",
        o.out
    );
    assert!(fx.git(&["status", "--porcelain"]).is_empty());
    assert_eq!(
        fx.git(&["rev-parse", "red/store"]),
        fx.git(&["rev-parse", "HEAD"])
    );
    assert!(
        fx.git(&["log", "-1", "--format=%s"])
            .starts_with("test(store): 테스트와 뼈대 (red)")
    );
    let st = fx.state();
    assert_eq!(st["store"]["stage"], json!("locked"));
    assert!(st["store"].get("g1_fp").is_none());
}

#[test]
fn 시험이_이미_커밋돼_있으면_빈_커밋_없이_태그만_옮긴다() {
    let fx = Fx::new();
    let fp = xtask::pipeline::tree_fp(&fx.root(), &["crates", "Cargo.toml", "Cargo.lock"]);
    fx.set_state(
        "store",
        &[
            ("stage", json!("red_ok")),
            ("mode", json!("lock")),
            ("g1_fp", json!(fp)),
        ],
    );
    let n = fx.git(&["rev-list", "--count", "HEAD"]);
    let o = fx.pl(&["lock", "store"]);
    assert!(
        o.out.contains("빈 커밋 없이 태그만") && o.out.contains("잠갔다: red/store"),
        "{}",
        o.out
    );
    assert_eq!(fx.git(&["rev-list", "--count", "HEAD"]), n);
    assert_eq!(
        fx.git(&["rev-parse", "red/store"]),
        fx.git(&["rev-parse", "HEAD"])
    );
}

#[test]
fn 잠긴_시험을_바로잡되_수가_바뀌면_거부한다() {
    let fx = Fx::new();
    fx.git(&["tag", "red/store"]);
    fx.write(
        "crates/store/tests/t.rs",
        &fx.read("crates/store/tests/t.rs")
            .replace("adds_two", "adds_twice"),
    );
    let o = fx.pl(&["amend", "store", "이름", "고침"]);
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(
        o.out
            .contains("바로잡고 다시 잠갔다: red/store (테스트 2개 그대로)")
    );
    fx.append("crates/store/tests/t.rs", "#[test]\nfn extra() {}");
    let before = fx.git(&["rev-parse", "HEAD"]);
    let o = fx.pl(&["amend", "store", "하나 더"]);
    assert!(
        o.code == 1 && o.err.contains("거부: 테스트 수가 바뀌었거나(2 → 3)"),
        "{}",
        o.err
    );
    assert_eq!(fx.git(&["rev-parse", "HEAD"]), before);
    assert!(fx.pl(&["amend", "store"]).err.contains("이유를 적는다"));
}

const ROUNDS: &str = "## 98차 작업 (시험)\n\n옛 차수 본문 한 줄.\n\n### 대조\n\n| 시험 · 문서 경로 | 판정 | 근거 |\n|---|---|---|\n\
| `crates/store/tests/t.rs` | 유지 | 옛 |\n\n## 99차 작업 (시험)\n\n이번 차수 본문.\n\n### 대조\n\n\
| 시험 · 문서 경로 | 판정 | 근거 |\n|---|---|---|\n| `crates/store/tests/t.rs` | 유지 | 지금 |";

fn brief_rounds(fx: &Fx) {
    fx.append(BRIEF, ROUNDS);
    fx.git(&["commit", "-qam", "차수 둘"]);
    fx.set_state("store", &[("stage", json!("reviewed"))]);
}

#[test]
fn tidy_는_옛_차수_절만_한_줄로_줄이고_커밋한다() {
    let fx = Fx::new();
    brief_rounds(&fx);
    let o = fx.pl(&["tidy", "store"]);
    assert_eq!(o.code, 0, "{}", o.err);
    let text = fx.read(BRIEF);
    let short = fx.git(&["rev-parse", "--short", "HEAD~1"]);
    let stub = format!(
        "## 98차 작업 (시험)\n- 끝남: 옛 차수 본문 한 줄. — 커밋 —(red) · —(green) · 전문: `git show {short}:{BRIEF}`\n"
    );
    assert!(text.contains(&stub), "{text}");
    assert!(text.contains("## 99차 작업 (시험)\n\n이번 차수 본문."));
    assert!(text.contains("## 필수 번호\n\n- S1") && text.contains("## 원본 동작 근거"));
    assert!(
        fx.git(&["log", "-1", "--format=%s"])
            .starts_with("docs: 문서 정리")
    );
    assert_eq!(fx.pl(&["tidy", "store"]).out.trim(), "바뀐 문서 없음");
}

#[test]
fn tidy_뒤_reopen_에서_새_표_하나로_gr_통과하고_옛_표만_고치면_실패한다() {
    let fx = Fx::new();
    brief_rounds(&fx);
    fx.pl(&["tidy", "store"]);
    fx.reopened(false);
    fx.write(BRIEF, &fx.read(BRIEF).replace("| 지금 |", "| 고침 |"));
    assert!(
        fx.pl(&["gate", "GR", "store"])
            .out
            .contains("✗ 대조 표 없음")
    );
    fx.append(BRIEF, "## 100차 작업 (시험)\n\n새 차수.");
    fx.table(&[("`crates/store/tests/t.rs`", "유지", "새")]);
    let o = fx.pl(&["gate", "GR", "store"]);
    assert!(o.code == 0 && o.out.contains("GR 통과"), "{}", o.out);
}

#[test]
fn tidy_는_다시_연_모듈을_건너뛰고_합쳐진_지시서도_새_표로_통과한다() {
    let fx = Fx::new();
    brief_rounds(&fx);
    fx.pl(&["reopen", "store", "자체 시험"]);
    let o = fx.pl(&["tidy", "store"]);
    assert!(
        o.out
            .contains("건너뜀: tidy store — 까닭(차수 진행 중: 할 일 · 대조 먼저)"),
        "{}",
        o.out
    );
    fx.set_state(
        "store",
        &[("stage", json!("reviewed")), ("reconcile", json!(false))],
    );
    fx.pl(&["tidy", "store"]);
    fx.set_state(
        "store",
        &[("stage", json!("r")), ("reconcile", json!(true))],
    );
    fx.append(BRIEF, "## 100차 작업 (시험)\n\n새 차수.");
    fx.table(&[("`crates/store/tests/t.rs`", "유지", "새")]);
    assert!(fx.pl(&["gate", "GR", "store"]).out.contains("GR 통과"));
}

#[test]
fn backlog_정리는_끝난_줄과_기록_글을_지우고_남은_일을_둔다() {
    let fx = Fx::new();
    fx.write(
        "docs/dev/backlog.md",
        "# 남은 일\n\n## 묶음 A\n\n- [x] 끝남\n  - 끝난 일의 밑줄\n- [ ] 남음 하나\n\n## 묶음 B\n\n- [x] 다 끝남\n\n\
         ## 진행 기록 (어제)\n\n기록 글.\n- [ ] 남음 둘\n  - 남은 일의 밑줄\n",
    );
    let changed = xtask::pipeline::tidy_backlog(&fx.root(), false).unwrap();
    assert_eq!(changed, vec!["docs/dev/backlog.md".to_string()]);
    let text = fx.read("docs/dev/backlog.md");
    for keep in ["- [ ] 남음 하나", "- [ ] 남음 둘", "  - 남은 일의 밑줄"] {
        assert!(text.contains(keep), "{text}");
    }
    for gone in ["끝남", "끝난 일", "묶음 B", "기록 글"] {
        assert!(!text.contains(gone), "{text}");
    }
}

#[test]
fn tidy_all_은_빈_문서를_지우고_한_커밋으로_남긴다() {
    let fx = Fx::new();
    fx.write("docs/misc/empty.md", "# 빈 문서\n");
    fx.write("docs/dev/modules/x.md", "# 지키는 곳\n");
    fx.git(&["add", "-A"]);
    fx.git(&["commit", "-qm", "문서"]);
    let o = fx.pl(&["tidy", "--all", "--dry-run"]);
    assert!(
        o.out.contains("tidy 빈 문서 지움: docs/misc/empty.md")
            && fx.path("docs/misc/empty.md").exists()
    );
    let o = fx.pl(&["tidy", "--all"]);
    assert!(o.out.contains("커밋했다: docs: 문서 정리"), "{}", o.out);
    assert!(!fx.path("docs/misc/empty.md").exists() && fx.path("docs/dev/modules/x.md").exists());
}

#[test]
fn 검토_판정과_되돌림_한도() {
    let fx = Fx::new();
    fx.set_state("store", &[("stage", json!("n3"))]);
    assert!(
        fx.pl(&["review", "store", "몰라"])
            .err
            .contains("판정은 통과 또는 되돌림")
    );
    assert_eq!(
        fx.pl(&["review", "store", "되돌림", "다시"]).out.trim(),
        "store: 테스트 잠김"
    );
    fx.set_state("store", &[("stage", json!("n3"))]);
    fx.pl(&["review", "store", "되돌림"]);
    fx.set_state("store", &[("stage", json!("n3"))]);
    assert_eq!(
        fx.pl(&["review", "store", "되돌림"]).out.trim(),
        "store: 사람에게 넘김"
    );
    let log = fx.state()["store"]["log"].clone();
    assert_eq!(log[0], json!("N3 되돌림: 다시"));
}

#[test]
fn 쓰는_법과_모르는_것() {
    let fx = Fx::new();
    for args in [
        vec!["pipeline"],
        vec!["pipeline", "nope"],
        vec!["pipeline", "start"],
        vec!["pipeline", "gate", "GX", "store"],
    ] {
        let o = fx.xtask(&args);
        assert_eq!(o.code, 1);
        assert!(o.err.starts_with("그래프 실행기."), "{}", o.err);
    }
    let o = fx.pl(&["start", "N1", "nobody"]);
    assert!(
        o.err
            .starts_with("모르는 모듈: nobody (있는 것: store, secrets, ai, market"),
        "{}",
        o.err
    );
    assert!(
        fx.pl(&["gate-batch", "G9", "ai"])
            .err
            .contains("쓰는 법: cargo xtask pipeline gate-batch")
    );
    assert!(
        fx.pl(&["cache"])
            .err
            .contains("쓰는 법: cargo xtask pipeline cache clear")
    );
    assert_eq!(
        fx.pl(&["cache", "clear"]).out.trim(),
        "검사 캐시를 지웠다 (.pipeline/cache)"
    );
    assert_eq!(fx.pl(&["flaky"]).out.trim(), "흔들린 시험 기록 없음");
    fx.write(
        ".pipeline/flaky.json",
        r#"{"a::b": {"count": 2, "last": "어제"}, "c::d": {"count": 5}}"#,
    );
    assert_eq!(
        fx.pl(&["flaky"]).out,
        "  5번  c::d  (마지막 ?)\n  2번  a::b  (마지막 어제)\n"
    );
}

#[test]
fn 프롬프트는_새_명령_이름을_적는다() {
    let fx = Fx::new();
    let o = fx.pl(&["prompt", "N1", "store"]);
    assert_eq!(o.code, 0);
    assert!(
        o.out.contains("cargo xtask pipeline gate G1 store")
            && !o.out.contains("scripts/")
            && !o.out.contains("pipeline.py"),
        "{}",
        o.out
    );
    assert!(o.out.contains("`crates/store/`") && o.out.contains("\n저장소: `"));
    assert!(o.all().contains("cargo xtask red store"));
}
