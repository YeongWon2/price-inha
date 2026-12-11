//! 묶음 관문(gate-batch): 여러 모듈의 관문을 한 번에 돌리고 결과를 모듈마다 나눈다.

use super::gate::{gate_check, gate_fail, gate_pass, need, verify_cmd};
use super::scope::scope_problems;
use super::{Ctx, Res, Stop, cmd, label, out, stop};
use regex::Regex;
use std::collections::BTreeSet;

/// 한 번 돈 verify 출력을 모듈마다 나눈다: 모듈 이름이 적힌 ✗ 는 그 모듈에, 모듈 밖 검사나 묶음 밖 모듈의 ✗ 는
/// 아래 줄에 적힌 crates/<모듈>/ 에(묶음 모듈이 안 적혔으면 묶음 전부에) 매긴다.
fn attribute(o: &str, mods: &[String]) -> Vec<(String, Vec<String>)> {
    let mut res: Vec<(String, Vec<String>)> =
        mods.iter().map(|m| (m.clone(), Vec::new())).collect();
    let mut blocks: Vec<Vec<String>> = Vec::new();
    let mut open = false;
    for line in o.lines() {
        if ["✓ ", "✗ ", "건너뜀:", "캐시:", "G2 "]
            .iter()
            .any(|p| line.starts_with(p))
        {
            open = line.starts_with("✗ ");
            if open {
                blocks.push(vec![line.to_string()]);
            }
        } else if open && let Some(b) = blocks.last_mut() {
            b.push(line.to_string());
        }
    }
    let pats = [
        r"^✗ 3 테스트: (\w+)",
        r"^✗ [48] [^:—]*: (\w+)",
        r"^✗ 5b? [^(]*\((\w+)\)",
        r"^✗ 3[wle] [^:]*: (\w+)",
    ];
    let rxs: Vec<Regex> = pats.iter().filter_map(|p| Regex::new(p).ok()).collect();
    let crate_rx = Regex::new(r"crates/(\w+)/").ok();
    for b in blocks {
        let mut who: Vec<String> = Vec::new();
        for r in &rxs {
            if let Some(c) = r.captures(&b[0]) {
                if mods.contains(&c[1].to_string()) {
                    who = vec![c[1].to_string()];
                }
                break;
            }
        }
        if who.is_empty() {
            let all = b.join("\n");
            let named: BTreeSet<String> = crate_rx
                .as_ref()
                .map(|r| {
                    r.captures_iter(&all)
                        .map(|c| c[1].to_string())
                        .filter(|x| mods.contains(x))
                        .collect()
                })
                .unwrap_or_default();
            who = if named.is_empty() {
                mods.to_vec()
            } else {
                named.into_iter().collect()
            };
        }
        for m in who {
            if let Some(slot) = res.iter_mut().find(|(x, _)| *x == m) {
                slot.1.extend(b.iter().cloned());
            }
        }
    }
    res
}

/// 여러 모듈의 관문을 한 번에. GR 은 모듈마다, G1 은 시험 빌드를 한 번 하고 모듈마다 red,
/// G2 는 verify 를 한 번(묶음의 영향 범위) 돌리고 결과를 모듈마다 나눠 기록 · 커밋한다.
pub(crate) fn gate_batch(cx: &mut Ctx, a: &[String]) -> Res {
    if a.len() < 2 || need(&a[0]).is_none() {
        return stop("쓰는 법: cargo xtask pipeline gate-batch <GR|G1|G2> <모듈…>");
    }
    let g = a[0].clone();
    let mods: Vec<String> = a[1..].to_vec();
    let want = need(&g).unwrap_or("");
    for m in &mods {
        cx.module(m)?;
        let s = cx.stage(m);
        if s != want {
            return stop(format!(
                "아직 안 된다: {g} {m} 은 '{}' 단계에서 돌린다 (지금: {})",
                label(want)?,
                label(&s)?
            ));
        }
    }
    let mut failed: Vec<String> = Vec::new();
    if g == "GR" || g == "G1" {
        if g == "G1" {
            let mut c = cmd(&["cargo", "test", "--no-run"]);
            for m in &mods {
                c.push("-p".to_string());
                c.push(if m == "server" {
                    "price-inha".to_string()
                } else {
                    format!("pi-{m}")
                });
            }
            cx.run(&c, &[]); // 빌드는 한 번(오류는 모듈마다 red 가 보인다)
        }
        for m in &mods {
            let (code, o) = gate_check(cx, &g, m)?;
            out(&format!("=== {g} {m}\n{o}"));
            if code == 0 {
                match gate_pass(cx, &g, m) {
                    Ok(()) => {}
                    Err(Stop::Msg(e)) => {
                        out(&e);
                        failed.push(m.clone());
                    }
                    Err(e) => return Err(e),
                }
            } else {
                gate_fail(cx, &g, m, &o)?;
                failed.push(m.clone());
            }
        }
    } else {
        batch_g2(cx, &mods, &mut failed)?;
    }
    let n = mods.len();
    let tail = if failed.is_empty() {
        String::new()
    } else {
        format!(" — 실패: {}", failed.join(", "))
    };
    out(&format!(
        "\n묶음 {g}: 통과 {} / {n}{tail}",
        n - failed.len()
    ));
    if failed.is_empty() {
        Ok(())
    } else {
        Err(Stop::Code(1))
    }
}

fn batch_g2(cx: &mut Ctx, mods: &[String], failed: &mut Vec<String>) -> Res {
    let c = verify_cmd(cx, mods);
    let (code, o) = cx.run(&c, &[]);
    out(&o);
    let bad = scope_problems(cx)?;
    let mut per = attribute(&o, mods);
    if code != 0 && per.iter().all(|(_, v)| v.is_empty()) {
        per = mods
            .iter()
            .map(|m| {
                (
                    m.clone(),
                    vec!["✗ G2 실패(어느 모듈인지 나누지 못함)".to_string()],
                )
            })
            .collect();
    }
    for (m, mut lines) in per {
        if !bad.is_empty() {
            lines.push(format!("✗ 맡지 않은 곳을 고쳤다: {}", bad.join(", ")));
        }
        if lines.is_empty() {
            out(&format!("✓ G2 {m}"));
            gate_pass(cx, "G2", &m)?;
        } else {
            let fails: Vec<&str> = lines
                .iter()
                .filter(|l| l.starts_with('✗'))
                .map(String::as_str)
                .collect();
            out(&format!("✗ G2 {m}: {}", fails.join(" / ")));
            gate_fail(cx, "G2", &m, &lines.join("\n"))?;
            failed.push(m);
        }
    }
    Ok(())
}
