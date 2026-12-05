//! 16차 3번: 하루 AI 호출 상한(설정 `TeamWiring::ai_daily_limit`, 기본 비움 = 상한 없음). 켜져 있으면 한국 시각
//! 하루 안에 팀 논의로 AI를 부른 횟수를 세고, 상한에 닿으면 그날 남은 논의를 쉬고 한 번 알린다. 다음 날 다시 열리고,
//! 센 횟수는 다시 켜도 그날 안에서는 이어진다. 손절은 AI를 부르지 않으므로 그대로 나간다.
//!
//! 논의가 열렸는지는 시연용 가짜 AI가 받은 글의 수로 본다(논의가 열리면 AI가 불린다).

use std::time::{Duration, Instant};

use price_inha::{ENV_AI_DAILY_LIMIT, NOTICES_PATH, Settings, SettingsError};

use crate::common::{
    Bench, HYNIX, Plan, STEP, STOP, WATCHED, get, kst, monday, plus, settle, tuesday,
};

/// 상한에 닿았을 때의 알림 글(지시서 글자 그대로).
const CAPPED: &str = "오늘 AI 호출 상한에 닿아 논의를 쉽니다";

/// 논의 하나를 열어 본다(결과는 보지 않는다: 열렸는지는 AI가 불렸는지로 센다).
async fn discuss(bench: &Bench, topic: &str) {
    let _outcome = bench.crew().discuss(WATCHED, topic).await;
}

/// 지금까지 시연용 가짜 AI가 받은 글의 수.
fn calls(bench: &Bench) -> usize {
    bench.prompts().len()
}

/// 알림 목록 가운데 상한에 닿았다는 것들(제목 + 본문).
async fn capped_notices(bench: &Bench) -> Vec<String> {
    let reply = get(bench.addr(), &format!("{NOTICES_PATH}?after=0&max=200")).await;
    assert_eq!(reply.status, 200, "{}", reply.text);
    let list = reply.body.as_array().cloned().unwrap_or_default();
    list.iter()
        .map(|notice| format!("{} {}", notice["title"], notice["body"]))
        .filter(|text| text.contains(CAPPED))
        .collect()
}

// 검증: E30 E34 N5
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 상한_2로_켜면_세_번째_논의가_열리지_않고_알림이_한_번_가고_한국_자정_뒤_다시_열린다() {
    let bench = Plan::demo().ai_limit(2).start(kst(monday(), 23, 50)).await;

    discuss(&bench, "첫째").await;
    let after_first = calls(&bench);
    assert!(after_first > 0, "첫 논의는 AI를 부른다");
    discuss(&bench, "둘째").await;
    let after_second = calls(&bench);
    assert!(after_second > after_first, "둘째 논의도 연다");
    assert!(
        capped_notices(&bench).await.is_empty(),
        "상한 전에는 알리지 않는다"
    );

    discuss(&bench, "셋째").await;
    assert_eq!(
        calls(&bench),
        after_second,
        "상한에 닿으면 세 번째 논의는 AI를 부르지 않는다"
    );
    assert_eq!(
        capped_notices(&bench).await.len(),
        1,
        "사용자에게 한 번 알린다"
    );
    discuss(&bench, "넷째").await;
    assert_eq!(calls(&bench), after_second, "그날 남은 논의는 모두 쉰다");
    assert_eq!(
        capped_notices(&bench).await.len(),
        1,
        "같은 날 알림은 한 번이다"
    );

    // 한국 시각 자정이 지나면 센 수가 새로 시작해 다시 열린다.
    bench.set(kst(tuesday(), 0, 10));
    discuss(&bench, "다음 날 첫째").await;
    assert!(calls(&bench) > after_second, "다음 날은 다시 논의를 연다");
    bench.close().await;
}

// 검증: E30 N5
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 센_호출_수는_저장돼_다시_켜도_그날_안에서는_이어지고_다음_날은_새로_센다() {
    let bench = Plan::demo().ai_limit(2).start(kst(monday(), 10, 0)).await;
    discuss(&bench, "첫째").await;
    discuss(&bench, "둘째").await;
    assert!(calls(&bench) > 0);

    let bench = bench.reopen(plus(kst(monday(), 10, 0), 60)).await;
    discuss(&bench, "다시 켠 뒤").await;
    assert_eq!(
        calls(&bench),
        0,
        "다시 켜도 그날 센 수가 이어져 논의가 열리지 않는다"
    );

    let bench = bench.reopen(kst(tuesday(), 10, 0)).await;
    discuss(&bench, "다음 날").await;
    assert!(calls(&bench) > 0, "다음 날은 새로 센다");
    bench.close().await;
}

// 검증: E30 N5
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 상한을_비우면_논의가_몇_번이든_열리고_알림도_없다() {
    let bench = Plan::demo().start(kst(monday(), 10, 0)).await;
    let mut seen = 0;
    for round in 0..5 {
        discuss(&bench, &format!("{round}번째")).await;
        assert!(calls(&bench) > seen, "{round}번째 논의도 열린다");
        seen = calls(&bench);
    }
    assert!(
        capped_notices(&bench).await.is_empty(),
        "상한이 없으니 알리지 않는다"
    );
    bench.close().await;
}

// 검증: E34 E30
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 상한에_닿아도_손절은_그대로_나간다() {
    let bench = Plan::demo().ai_limit(1).start(kst(monday(), 10, 0)).await;
    bench.ready().await;
    discuss(&bench, "첫째").await;
    let used = calls(&bench);
    discuss(&bench, "둘째").await;
    assert_eq!(calls(&bench), used, "상한에 닿았다");

    let held = bench.holding(HYNIX).await;
    bench.quote(HYNIX, STOP - 1_000, plus(bench.now(), 1)).await;
    assert!(
        !bench.sells(HYNIX).await.is_empty(),
        "손절은 AI를 부르지 않으므로 상한과 무관하게 나간다: {held:?}"
    );
    bench.close().await;
}

/// 새 공시를 하나 더하고 20초씩 가며(가장 길게 [`STEP`]) 가짜 AI가 받은 글이 `from`보다 늘 때까지 기다린다.
/// 늘었으면 참, 그 시간 안에 안 늘었으면 거짓.
async fn woke_ai(bench: &Bench, receipt: &str, from: usize) -> bool {
    bench.data.disclose(WATCHED, receipt);
    let deadline = Instant::now() + STEP;
    while calls(bench) <= from {
        if Instant::now() >= deadline {
            return false;
        }
        bench.advance(20).await;
    }
    true
}

/// 17차 4번 시험 모양: 자료를 1초마다 가져오고 장이 열려 있어 새 공시가 scout를 깨운다.
fn waking_plan() -> Plan {
    Plan::demo().polling(Duration::from_secs(1))
}

// 검증: E30 E34 N5
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 상한이_없으면_새_공시가_scout_깨우기로_ai를_부른다() {
    let bench = waking_plan().start(kst(monday(), 10, 0)).await;
    bench.ready().await;
    bench.advance(40).await;
    let before = calls(&bench);
    assert!(
        woke_ai(&bench, "20261116000901", before).await,
        "상한이 없으면 새 공시로 scout가 깨어 AI를 부른다(시험이 깨우기 길을 열었는지의 대조)"
    );
    bench.close().await;
}

// 검증: E30 E34 N5
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn 상한_2를_채운_뒤에는_scout_깨우기도_ai를_부르지_않고_알림이_한_번_간다() {
    // (54차 대조) 상한은 AI 턴 단위이고 깨우기는 팀장 예비분을 쓰지 않는다. 다음 날 보관된 공시 논의가 몇 턴을
    // 먼저 써도 깨우기 몫이 남게 상한을 20으로 두고, 그날은 논의가 더 열리지 않을 때까지(상한을 다 쓸 때까지) 연다.
    let bench = waking_plan().ai_limit(20).start(kst(monday(), 10, 0)).await;
    bench.ready().await;
    bench.advance(40).await;
    let mut seen = calls(&bench);
    for round in 0..30 {
        discuss(&bench, &format!("{round}번째")).await;
        if calls(&bench) == seen {
            break;
        }
        seen = calls(&bench);
    }
    settle().await;
    let used = calls(&bench);
    assert!(used > 0, "두 논의가 AI를 불렀다");

    assert!(
        !woke_ai(&bench, "20261116000902", used).await,
        "상한에 닿았으니 새 공시가 와도 scout 깨우기 턴은 AI를 부르지 않는다"
    );
    assert_eq!(calls(&bench), used, "가짜 AI가 받은 글이 늘지 않았다");
    assert_eq!(
        capped_notices(&bench).await.len(),
        1,
        "상한 알림은 그날 한 번이다(깨우기가 더해 알리지 않는다)"
    );

    // 한국 시각 자정이 지나면 다시 센다. 장 밖 자료 사건은 장이 열릴 때까지 보관되므로
    // 다음 날 장 안(10:00)에서 깨우기를 본다.
    bench.set(kst(tuesday(), 10, 0));
    bench.advance(40).await;
    assert!(
        woke_ai(&bench, "20261116000903", calls(&bench)).await,
        "다음 날은 새로 세서 깨우기가 다시 AI를 부른다"
    );
    bench.close().await;
}

/// 설정 읽기 시험의 보관 폴더(만들지 않는다). 절대 경로여야 한다 — 윈도는 드라이브가 있어야 절대 경로다.
const CAP_HOME: &str = if cfg!(unix) {
    "/tmp/pi-ai-cap-settings"
} else {
    r"C:\tmp\pi-ai-cap-settings"
};

// 검증: E30 N5
#[test]
fn 설정에_하루_ai_호출_상한을_적으면_그_값이_쓰이고_비우면_상한이_없다() {
    let args = |extra: &[&str]| -> Vec<String> {
        let mut list = vec!["--home", CAP_HOME, "--demo"];
        list.extend_from_slice(extra);
        list.iter().map(|text| (*text).to_string()).collect()
    };
    let none = |_name: &str| -> Option<String> { None };

    let empty = Settings::parse(&args(&[]), &none, None).expect("설정을 읽어야 한다");
    assert_eq!(empty.ai_daily_limit, None, "비우면 상한 없음(기본)");

    let by_arg = Settings::parse(&args(&["--ai-daily-limit", "7"]), &none, None).unwrap();
    assert_eq!(by_arg.ai_daily_limit, Some(7), "인자로 적은 값");

    let env = |name: &str| (name == ENV_AI_DAILY_LIMIT).then(|| "12".to_string());
    let by_env = Settings::parse(&args(&[]), &env, None).unwrap();
    assert_eq!(by_env.ai_daily_limit, Some(12), "환경 변수로 적은 값");

    let both = Settings::parse(&args(&["--ai-daily-limit", "3"]), &env, None).unwrap();
    assert_eq!(both.ai_daily_limit, Some(3), "인자가 환경 변수보다 앞선다");
}

// 검증: E30 N5
#[test]
fn 하루_ai_호출_상한이_정수가_아니거나_0이면_받지_않는다() {
    let none = |_name: &str| -> Option<String> { None };
    for bad in ["0", "-1", "많이", "1.5"] {
        let args: Vec<String> = ["--home", CAP_HOME, "--ai-daily-limit", bad]
            .iter()
            .map(|text| (*text).to_string())
            .collect();
        let outcome = Settings::parse(&args, &none, None);
        assert!(
            matches!(
                outcome,
                Err(SettingsError::InvalidValue {
                    name: "--ai-daily-limit"
                })
            ),
            "{bad:?}는 받지 않는다: {:?}",
            outcome.map(|_| ())
        );
    }
}
