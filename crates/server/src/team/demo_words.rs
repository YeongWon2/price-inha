//! (작업 2026-12-10-demo-live) 체험판 가짜 AI의 글: 요청 글(종목 · 현재가 · 공시 · 뉴스 제목)과 체험판 계좌
//! ([`DemoDesk`]: 지금 시세 · 기준가 · 보유)를 읽어 미리 준비한 여러 문장 틀 가운데 골라 채운다. 고르는 차례는
//! 종목 · 값으로 정해 같은 요청에는 같은 글이 나온다. 바깥 AI를 부르지 않는다.
//!
//! 체험판인 줄은 화면 위 배지 하나로만 알린다: 이 글들에는 "시연" · "가짜" 같은 말을 쓰지 않는다.

use std::sync::Arc;

use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use serde_json::{Value, json};

use crate::demo::demo_name;

/// 체험판 계좌에서 가짜 AI가 읽는 것. 팀이 만들 때 이어 준다([`super::DemoAi::watch`]).
pub(crate) trait DemoDesk: Send + Sync {
    /// 그 종목의 지금 시세(통화 단위, 원 · 달러).
    fn price(&self, symbol: &str) -> Option<Decimal>;
    /// 그 종목의 기준가(지난 정규장 마지막 시세).
    fn reference(&self, symbol: &str) -> Option<Decimal>;
    /// 그 종목의 보유(보유중 매매의 근거 값). 없으면 없음.
    fn held(&self, symbol: &str) -> Option<Held>;
    /// 보유중인 종목들(만든 순서).
    fn holdings(&self) -> Vec<(String, Held)>;
    /// 지켜보는 종목들.
    fn watched(&self) -> Vec<String>;
}

/// 보유 하나의 근거 값(통화의 최소 단위 정수: 원 · 센트).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Held {
    pub(crate) entry: i64,
    pub(crate) stop: i64,
    pub(crate) target: i64,
}

/// 미국 종목(영문 기호)인가. 국내 종목은 숫자 6자리다.
fn is_us(symbol: &str) -> bool {
    symbol.chars().any(|c| c.is_ascii_alphabetic())
}

/// 통화 단위 값 → 최소 단위 정수(원은 그대로, 달러는 센트).
pub(super) fn minor(symbol: &str, price: Decimal) -> i64 {
    let scaled = if is_us(symbol) {
        price * Decimal::from(100)
    } else {
        price
    };
    scaled.trunc().to_i64().unwrap_or(0)
}

/// 최소 단위 정수를 읽기 좋은 값으로(원: `52,000원`, 달러: `$123.45`).
pub(crate) fn money(symbol: &str, amount: i64) -> String {
    if is_us(symbol) {
        format!("${}.{:02}", grouped(amount / 100), (amount % 100).abs())
    } else {
        format!("{}원", grouped(amount))
    }
}

/// 세 자리마다 쉼표.
fn grouped(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut out = String::new();
    for (index, c) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if value < 0 { format!("-{out}") } else { out }
}

/// 바뀐 비율(%, 소수 한 자리, 부호 붙임): `(now ÷ base − 1) × 100`을 반올림한다.
pub(super) fn change(now: i64, base: i64) -> String {
    if base == 0 {
        return "0.0%".to_string();
    }
    let tenths =
        (i128::from(now - base) * 2_000 / i128::from(base) + i128::from(now >= base) * 2 - 1) / 2;
    let sign = if now >= base { "+" } else { "-" };
    format!("{sign}{}.{}%", tenths.abs() / 10, tenths.abs() % 10)
}

/// 글자들로 정하는 고르기 번호(같은 글자면 같은 번호).
fn pick(keys: &[&str], len: usize) -> usize {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for key in keys {
        for byte in key.bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    }
    usize::try_from(hash % u64::try_from(len.max(1)).unwrap_or(1)).unwrap_or(0)
}

/// 가짜 AI가 읽은 한 요청: 대화 전체와 체험판 계좌.
pub(crate) struct Seen<'a> {
    pub(crate) conversation: &'a str,
    pub(crate) desk: Option<&'a Arc<dyn DemoDesk>>,
}

impl Seen<'_> {
    /// 요청 글의 종목(`종목 <기호>`의 마지막 것).
    fn symbol(&self) -> Option<String> {
        let rest = self.conversation.rsplit("종목 ").next()?;
        if !self.conversation.contains("종목 ") {
            return None;
        }
        let symbol: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        (!symbol.is_empty()).then_some(symbol)
    }

    /// 요청 글의 `현재가 <값>`(끝에서부터 읽을 수 있는 첫 것, 정수 부분 · 쉼표 무시). 담당 글의
    /// `현재가 $1.00`처럼 숫자로 시작하지 않는 것은 건너뛴다.
    pub(crate) fn price(&self) -> Option<i64> {
        self.conversation
            .rmatch_indices("현재가 ")
            .find_map(|(at, head)| leading_int(&self.conversation[at + head.len()..]))
    }

    /// 현재가를 최소 단위로(원은 그대로, 미국 종목은 정수 달러 × 100). 보유 · 기준가와 견줄 때 쓴다.
    fn minor_price(&self, symbol: &str) -> Option<i64> {
        self.price()
            .map(|price| if is_us(symbol) { price * 100 } else { price })
    }

    /// 요청 글의 새 공시 · 새 뉴스 제목(마지막 것): (뉴스인가, 제목).
    fn headline(&self) -> Option<(bool, String)> {
        let disclosure = self.conversation.rfind("새 공시");
        let news = self.conversation.rfind("새 뉴스");
        let (is_news, at) = match (disclosure, news) {
            (Some(d), Some(n)) if n > d => (true, n),
            (Some(d), _) => (false, d),
            (None, Some(n)) => (true, n),
            (None, None) => return None,
        };
        let rest = &self.conversation[at..];
        let start = rest.find(": ")? + 2;
        let title = &rest[start..];
        let end = [" · 종목", ". 살펴볼", "\n"]
            .iter()
            .filter_map(|stop| title.find(stop))
            .min()
            .unwrap_or(title.len());
        let title = title[..end].trim();
        (!title.is_empty()).then(|| (is_news, title.to_string()))
    }

    /// 그 종목의 보유.
    fn held(&self, symbol: &str) -> Option<Held> {
        self.desk.and_then(|desk| desk.held(symbol))
    }

    /// 그 종목의 기준가(최소 단위).
    fn reference(&self, symbol: &str) -> Option<i64> {
        self.desk
            .and_then(|desk| desk.reference(symbol))
            .map(|price| minor(symbol, price))
    }
}

/// 뉴스 공시 시세 담당의 논의 글: 받아 온 공시 · 뉴스를 종목 이름과 함께 알리고 전략 · 리스크 담당을 부른다.
pub(crate) fn scout_talk(seen: &Seen) -> String {
    let symbol = seen.symbol().unwrap_or_default();
    let name = demo_name(&symbol);
    let ask = "@strategy @risk 의견 부탁드립니다.";
    match seen.headline() {
        Some((false, title)) => format!("{name} 공시가 올라왔습니다 — {title}. {ask}"),
        Some((true, title)) => format!("{name} 관련 뉴스를 가져왔습니다 — {title}. {ask}"),
        None => match seen.minor_price(&symbol) {
            Some(price) => format!(
                "{name} 현재가 {}에서 시세가 움직였습니다. {ask}",
                money(&symbol, price)
            ),
            None => format!("{name} 새 자료를 확인했습니다. {ask}"),
        },
    }
}

/// 전략 담당의 논의 글: 시세 흐름(기준가 대비)이나 보유 손익으로 의견을 낸다.
pub(crate) fn strategy_talk(seen: &Seen) -> String {
    let symbol = seen.symbol().unwrap_or_default();
    let name = demo_name(&symbol);
    let Some(price) = seen.minor_price(&symbol) else {
        return format!("{name} 현재가를 받은 뒤 다시 보겠습니다.");
    };
    let now = money(&symbol, price);
    if let Some(held) = seen.held(&symbol) {
        let pnl = change(price, held.entry);
        return format!(
            "{name} 평균 단가 {} 대비 {pnl}입니다. 목표가 {}에 닿으면 이익을 확정하는 게 좋겠습니다(현재가 {now}).",
            money(&symbol, held.entry),
            money(&symbol, held.target)
        );
    }
    match seen.reference(&symbol) {
        Some(reference) if price < reference => {
            let options = [
                "{name} 현재가 {now}, 기준가 대비 {pct}로 내림 흐름입니다. 반등을 확인하기 전까지는 서두르지 않겠습니다.",
                "{name} 현재가 {now}, 기준가보다 {pct} 낮습니다. 흐름이 돌아서는지 먼저 보겠습니다.",
            ];
            fill(
                options[pick(&[&symbol, &now], options.len())],
                name,
                &now,
                &change(price, reference),
            )
        }
        Some(reference) => {
            let options = [
                "{name} 현재가 {now}, 기준가 대비 {pct}로 오름 흐름이 이어지고 있어 진입할 만합니다.",
                "{name} 현재가 {now}, 기준가보다 {pct} 높습니다. 추세를 따라 들어가 볼 만합니다.",
            ];
            fill(
                options[pick(&[&symbol, &now], options.len())],
                name,
                &now,
                &change(price, reference),
            )
        }
        None => {
            let options = [
                "{name} 현재가 {now} 근처에서 수급이 받쳐 주고 있어 진입할 만합니다.",
                "{name} {now}에서 거래가 붙고 있습니다. 비중을 작게 시작해 볼 만합니다.",
            ];
            fill(
                options[pick(&[&symbol, &now], options.len())],
                name,
                &now,
                "",
            )
        }
    }
}

/// 리스크 담당의 논의 글: 손절가와 감당할 손실로 의견을 낸다.
pub(crate) fn risk_talk(seen: &Seen) -> String {
    let symbol = seen.symbol().unwrap_or_default();
    let name = demo_name(&symbol);
    let Some(price) = seen.minor_price(&symbol) else {
        return format!("{name} 현재가를 모르면 손절가를 정할 수 없습니다.");
    };
    if let Some(held) = seen.held(&symbol) {
        return format!(
            "{name} 손절가 {} 선을 지키고 있습니다. 현재가 {}에서 남은 여유는 {}입니다.",
            money(&symbol, held.stop),
            money(&symbol, price),
            change(price, held.stop)
        );
    }
    let stop = money(&symbol, price * 95 / 100);
    let now = money(&symbol, price);
    let options = [
        "{name} 손절가를 {pct}(현재가 {now}의 95%)에 두면 감당할 만한 위험입니다.",
        "{name} {now}에서 5% 아래인 {pct}에 손절선을 두면 손실이 계좌 한도 안에 듭니다.",
    ];
    fill(
        options[pick(&[&symbol, &now, "risk"], options.len())],
        name,
        &now,
        &stop,
    )
}

/// 문장 틀의 `{name}` · `{now}` · `{pct}`를 채운다.
fn fill(template: &str, name: &str, now: &str, pct: &str) -> String {
    template
        .replace("{name}", name)
        .replace("{now}", now)
        .replace("{pct}", pct)
}

/// 점수 턴의 근거 글.
pub(crate) fn score_reason(seen: &Seen) -> String {
    let symbol = seen.symbol().unwrap_or_default();
    let name = demo_name(&symbol);
    match seen.minor_price(&symbol) {
        Some(price) => format!(
            "{name} 현재가 {} 기준 손익비가 맞습니다",
            money(&symbol, price)
        ),
        None => format!("{name} 자료를 바탕으로 매긴 점수입니다"),
    }
}

/// 팀장 판단. 보유 종목은 현재가가 목표가에 닿았으면 팔고 아니면 지켜본다. 보유하지 않은 종목은 기준가보다
/// 내렸으면 지켜보고, 아니면(오른 종목 · 기준가를 모르면) 산다. 현재가를 모르면 지켜본다.
pub(crate) fn verdict(seen: &Seen) -> Value {
    let symbol = seen.symbol().unwrap_or_default();
    let name = demo_name(&symbol);
    let (Some(price), Some(amount)) = (seen.minor_price(&symbol), seen.price()) else {
        return json!({
            "decision": "watch",
            "reason": format!("{name} 현재가를 아직 받지 못했습니다"),
            "revisit": "시세가 오면"
        });
    };
    let now = money(&symbol, price);
    if let Some(held) = seen.held(&symbol) {
        let target = money(&symbol, held.target);
        if price >= held.target {
            let pnl = change(price, held.entry);
            return json!({
                "decision": "sell",
                "hypothesis": format!("{name} 현재가 {now}로 목표가 {target}에 닿아 이익({pnl})을 확정할 때입니다"),
                "trigger": format!("{name} 목표가 {target} 도달 · 현재가 {now}"),
                "entry": amount, "stop": held.stop, "target": held.target,
                "expected_value": (price - held.entry).max(1),
                "summary": format!("{name} 목표가에 닿았습니다. 평균 단가 {} 대비 {pnl}로 이익을 확정합니다.", money(&symbol, held.entry)),
                "reversal": format!("{name} 목표가 위에서 거래량과 함께 더 오르면 일부를 남깁니다")
            });
        }
        return json!({
            "decision": "watch",
            "reason": format!("{name} 보유 중 — 현재가 {now}, 손절가 {}, 목표가 {target} — 아직 어느 쪽에도 닿지 않았습니다", money(&symbol, held.stop)),
            "revisit": format!("목표가 {target}이나 손절가 {}에 닿으면", money(&symbol, held.stop))
        });
    }
    if let Some(reference) = seen
        .reference(&symbol)
        .filter(|reference| price < *reference)
    {
        let base = money(&symbol, reference);
        return json!({
            "decision": "watch",
            "reason": format!("{name} 현재가 {now}, 기준가 {base}보다 {} 낮아 내림 흐름입니다", change(price, reference)),
            "revisit": format!("기준가 {base} 위로 다시 올라서면")
        });
    }
    let flow = seen
        .reference(&symbol)
        .map(|reference| format!("기준가 대비 {}", change(price, reference)))
        .unwrap_or_else(|| "수급 개선".to_string());
    let cause = seen
        .headline()
        .map(|(_, title)| title)
        .unwrap_or_else(|| "시세 흐름".to_string());
    json!({
        "decision": "buy",
        "hypothesis": format!("{name} 현재가 {now}({flow})에서 오름 흐름이 목표가까지 이어진다"),
        "trigger": format!("{name} {cause} · 현재가 {now}"),
        "entry": amount, "stop": amount * 95 / 100, "target": amount * 110 / 100,
        "expected_value": amount * 5 / 100,
        "summary": format!("{name} {now}에 매수합니다. 손절가 {}, 목표가 {}입니다.", money(&symbol, price * 95 / 100), money(&symbol, price * 110 / 100)),
        "reversal": format!("{name} 손절가 {} 아래로 내려가면 판단이 틀린 것입니다", money(&symbol, price * 95 / 100))
    })
}

/// 매매 담당의 주문 안 설명.
pub(crate) fn draft(seen: &Seen, sell: bool) -> Value {
    let symbol = seen.symbol().unwrap_or_default();
    let name = demo_name(&symbol);
    if sell {
        json!({"side": "sell", "note": format!("{name} 보유 수량을 팀장 판단대로 모두 팝니다")})
    } else {
        json!({"side": "buy", "note": format!("{name} 규칙 엔진이 정한 수량 · 가격으로 삽니다")})
    }
}

/// 복기 담당의 복기 글(팔린 매매): 들어간 값과 지금 시세로 손익을 세고 가설을 되짚는다.
pub(crate) fn review_note(seen: &Seen) -> String {
    let symbol = seen.symbol().unwrap_or_default();
    let name = demo_name(&symbol);
    let hypothesis = line_after(seen.conversation, "가설: ").unwrap_or_default();
    let entry = line_after(seen.conversation, "들어간 값: ").and_then(|text| leading_int(&text));
    let exit = seen
        .desk
        .and_then(|desk| desk.price(&symbol))
        .map(|price| minor(&symbol, price));
    match (entry, exit) {
        (Some(entry), Some(exit)) => {
            let pnl = change(exit, entry);
            let read = if exit >= entry {
                "맞았습니다"
            } else {
                "빗나갔습니다"
            };
            format!(
                "{name} 매매는 {}에 사서 {} 근처에서 정리해 손익 {pnl}입니다. 가설 '{hypothesis}'는 이번에는 {read}. \
                 들어간 근거와 손절 · 목표가를 지켰는지 다음 판단에도 같은 기준으로 보겠습니다.",
                money(&symbol, entry),
                money(&symbol, exit)
            )
        }
        _ => format!(
            "{name} 매매의 근거(가설 '{hypothesis}')를 되짚었습니다. 손익은 체결 기록으로 다시 확인하겠습니다."
        ),
    }
}

/// 복기 담당의 교훈(결정 메모 정산): 그 기간 수익률을 인용해 가설을 되짚는다.
pub(crate) fn lesson_note(seen: &Seen) -> String {
    let symbol = seen.symbol().unwrap_or_default();
    let name = demo_name(&symbol);
    let result = line_after(seen.conversation, "결과: ").unwrap_or_default();
    let ret = result
        .split(" · ")
        .find_map(|part| part.strip_prefix("수익률 "))
        .unwrap_or("0%")
        .to_string();
    let days = result
        .split(" · ")
        .find_map(|part| part.strip_prefix("보유 "))
        .unwrap_or("몇 거래일")
        .to_string();
    let hypothesis = line_after(seen.conversation, "가설: ").unwrap_or_default();
    let up = !ret.starts_with('-');
    let (shown, next) = if up {
        (
            "방향 판단이 맞았음을 보여 줍니다",
            "오름 흐름이 확인된 뒤 들어가는 기준을 이어 가겠습니다",
        )
    } else {
        (
            "방향 판단이 빗나갔음을 보여 줍니다",
            "기준가 아래에서는 서두르지 않는 기준을 더 지키겠습니다",
        )
    };
    format!(
        "{name} 판단 뒤 {days} 수익률 {ret}는 {shown}. 가설 '{hypothesis}' 가운데 흐름에 대한 부분이 {}. 다음 비슷한 판단에는 {next}.",
        if up {
            "뒷받침됐습니다"
        } else {
            "반박됐습니다"
        }
    )
}

/// 그 머리 뒤의 한 줄(마지막 것).
fn line_after(text: &str, head: &str) -> Option<String> {
    let at = text.rfind(head)?;
    let rest = &text[at + head.len()..];
    Some(rest.lines().next().unwrap_or_default().trim().to_string())
}

/// 글 앞의 정수(쉼표 무시).
fn leading_int(text: &str) -> Option<i64> {
    let digits: String = text
        .chars()
        .filter(|c| *c != ',')
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 값은_쉼표와_통화로_읽기_좋게_쓴다() {
        assert_eq!(money("005930", 52_000), "52,000원");
        assert_eq!(money("005930", 1_234_567), "1,234,567원");
        assert_eq!(money("AAPL", 12_345), "$123.45");
        assert_eq!(change(110, 100), "+10.0%");
        assert_eq!(change(95, 100), "-5.0%");
    }

    #[test]
    fn 요청_글에서_종목_현재가_공시_제목을_읽는다() {
        let text =
            "새 공시 [출처 demo · 바깥 글]: 삼성전자 자기주식취득결정 · 종목 005930 · 현재가 52000";
        let seen = Seen {
            conversation: text,
            desk: None,
        };
        assert_eq!(seen.symbol().as_deref(), Some("005930"));
        assert_eq!(seen.price(), Some(52_000));
        assert_eq!(
            seen.headline(),
            Some((false, "삼성전자 자기주식취득결정".to_string()))
        );
        let talk = scout_talk(&seen);
        assert!(talk.contains("삼성전자 공시가 올라왔습니다"), "{talk}");
        assert!(talk.contains("@strategy @risk"), "{talk}");
    }
}
