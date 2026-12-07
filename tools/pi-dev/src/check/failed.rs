//! 실패한 cargo 시험 출력에서 실패한 시험과 그 까닭만 골라 보인다.
//!
//! 끝 몇 줄만 자르면 앞 시험 대상의 실패가 잘려 어느 시험이 왜 실패했는지 모른다(흔들림을 쫓지 못함).
//! 시험마다 `---- <이름> stdout ----` 덩이(패닉 자리 · 메시지)와 cargo의 실패 대상 줄을 모은다.
//! 덩이가 없으면(컴파일 오류 · 실행 파일이 통째로 죽음) 끝 `n`줄을 그대로 보인다.
//! 판정은 바꾸지 않으므로 크레이트 검사 캐시 지문(`RUST_RUN`)에 넣지 않는다.

/// 한 시험 덩이에서 보이는 줄 수.
const BLOCK_MAX: usize = 15;
/// 모두 합쳐 보이는 줄 수.
const TOTAL_MAX: usize = 150;

fn block_head(s: &str) -> bool {
    s.starts_with("---- ") && s.ends_with(" ----")
}

/// cargo가 실패한 시험 대상을 알리는 줄(`error: test failed, …` · `error: 2 targets failed:`와 그 목록).
fn target_line(s: &str) -> bool {
    s.starts_with("error: test failed") || (s.starts_with("error: ") && s.ends_with(" failed:")) || {
        let t = s.trim_start();
        t.len() < s.len() && t.starts_with("`-p ")
    }
}

/// 실패한 시험 · 까닭 · 실패 대상만 고른 글. 고를 덩이가 없으면 끝 `n`줄.
#[must_use]
pub fn report(out: &str, n: usize) -> String {
    let (mut picked, mut targets) = (Vec::<String>::new(), Vec::<String>::new());
    let mut block: Option<usize> = None;
    for line in out.lines() {
        let s = line.trim_end();
        if block_head(s) {
            picked.push(s.to_string());
            block = Some(0);
            continue;
        }
        if let Some(k) = block {
            if s == "failures:" || s.starts_with("test result:") {
                block = None;
            } else {
                if s.trim().is_empty() || s.starts_with("note: run with `RUST_BACKTRACE") {
                    continue;
                }
                if k < BLOCK_MAX {
                    picked.push(format!("  {s}"));
                } else if k == BLOCK_MAX {
                    picked.push("  …".into());
                }
                block = Some(k + 1);
                continue;
            }
        }
        if target_line(s) {
            targets.push(s.to_string());
        }
    }
    if picked.is_empty() {
        return crate::core::proc::tail(out.trim(), n);
    }
    let mut lines = vec!["실패한 시험:".to_string()];
    lines.extend(picked);
    if lines.len() > TOTAL_MAX {
        let more = lines.len() - TOTAL_MAX;
        lines.truncate(TOTAL_MAX);
        lines.push(format!("… (줄 {more}개 더)"));
    }
    lines.extend(targets);
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::report;

    const OUT: &str = "     Running tests/a.rs (target/a)

running 2 tests
test t1 ... ok
test t2 ... FAILED

failures:

---- t2 stdout ----
thread 't2' panicked at tests/a.rs:9:5:
가짜가 살아 있다
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    t2

test result: FAILED. 1 passed; 1 failed
     Running tests/b.rs (target/b)
test result: ok. 30 passed; 0 failed
error: 1 target failed:
    `-p pi-x --test a`
";

    #[test]
    fn picks_failed_test_and_reason() {
        let got = report(OUT, 3);
        assert_eq!(
            got,
            "실패한 시험:\n---- t2 stdout ----\n  thread 't2' panicked at tests/a.rs:9:5:\n  가짜가 살아 있다\nerror: 1 target failed:\n    `-p pi-x --test a`"
        );
    }

    #[test]
    fn falls_back_to_tail_without_blocks() {
        let out = "   Compiling x\nerror[E0425]: cannot find value `y`\nerror: could not compile `x`";
        assert_eq!(report(out, 2), "error[E0425]: cannot find value `y`\nerror: could not compile `x`");
    }

    #[test]
    fn long_block_is_cut() {
        let body = (0..40).map(|i| format!("줄{i}")).collect::<Vec<_>>().join("\n");
        let out = format!("---- t stdout ----\n{body}\n\nfailures:\n    t\n");
        let got = report(&out, 5);
        assert!(got.contains("  줄14") && !got.contains("  줄15") && got.contains("  …"), "{got}");
    }
}
