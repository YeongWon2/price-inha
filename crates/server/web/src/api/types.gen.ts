// 서버 응답 형(결정 42): 서버 Rust 구조체에서 만든 파일이라 손으로 고치지 않는다.
// 다시 만들기: PI_WRITE_WEB_TYPES=1 cargo test -p price-inha --test round83 화면_형

export type Trend = "up" | "down" | "flat";

export type CashLine = {
/**
 * 통화 글자(`KRW` · `USD`).
 */
currency: string,
/**
 * 쓸 수 있는 돈.
 */
available: string,
/**
 * 주문에 묶인 돈.
 */
held: string,
/**
 * 결제 전 돈.
 */
unsettled: string, };

export type HoldingLine = {
/**
 * 종목 코드.
 */
symbol: string,
/**
 * 시장(`kr` · `us`).
 */
market: string,
/**
 * 통화 글자.
 */
currency: string,
/**
 * 수량.
 */
quantity: string,
/**
 * 평균 단가.
 */
average_price: string,
/**
 * 지금 값(받은 시세).
 */
last_price: string | null,
/**
 * 평가 = 수량 × 지금 값.
 */
value: string | null,
/**
 * 평가 손익 = 평가 − 수량 × 평균 단가.
 */
pnl: string | null,
/**
 * 평가 손익의 오름내림.
 */
trend: Trend | null, };

export type EquityLine = {
/**
 * 통화 글자.
 */
currency: string,
/**
 * 평가액.
 */
total: string,
/**
 * 그날 시작 평가액.
 */
day_start: string,
/**
 * 오늘 손익 = 평가액 − 그날 시작.
 */
day_pnl: string,
/**
 * 오늘 손익의 오름내림.
 */
day_trend: Trend,
/**
 * 최고 평가액.
 */
peak: string,
/**
 * 낙폭 %(판정과 같은 셈, 소수 둘째 자리).
 */
drawdown_pct: string,
/**
 * 낙폭 한도 %.
 */
drawdown_limit_pct: string | null,
/**
 * 낙폭 막대 비율 = 낙폭 ÷ 한도(0~1, [`drawdown_ratio`]).
 */
drawdown_ratio: string | null, };

export type AccountReply = {
/**
 * 늘 `paper`(모의계좌).
 */
account: "paper",
/**
 * 통화마다 현금.
 */
cash: Array<CashLine>,
/**
 * 보유 종목(수량 0은 빼요).
 */
holdings: Array<HoldingLine>,
/**
 * 통화마다 평가액.
 */
equity: Array<EquityLine>, };
