// 계좌 · 운용 화면 시험의 응답 모양(server 30차 · C31): `GET /api/account` · `GET /api/team`.
// 오름내림 · 낙폭 비율은 서버가 계산해 보낸다(작업 2026-12-11-account-types) — 따로 주지 않으면 서버와 같은 셈으로 채운다.
import type { AccountReply, HoldingLine, TeamReply, Trend } from "../../web/src/account/model";

/** 팀 상태 응답. 단추 판정은 서버와 같은 판정으로 채운다(작업 2026-12-11-team-types: 전체 정지만 다시 시작, 그 밖은 정지). */
export function team(state: string, plan: TeamReply["plan"] = null, reason: string | null = null): TeamReply {
  const full_stop = state === "full_stop";
  return {
    state: state as TeamReply["state"],
    plan,
    reason,
    notice: null,
    stop_cause: null,
    can_stop: !full_stop,
    can_restart: full_stop,
  };
}

/** 십진수 글자의 오름내림(서버 `Trend::of`와 같은 판정). */
function trendOf(value: string): Trend {
  if (/^[+-]?0*(\.0*)?$/.test(value)) return "flat";
  return value.startsWith("-") ? "down" : "up";
}

/** 낙폭 비율(서버 `drawdown_ratio`와 같은 판정): 한도가 없거나 0 이하면 없음, 0~1로 자른다. */
function ratioOf(drawdown: string, limit: string | null): string | null {
  if (limit === null || Number(limit) <= 0) return null;
  return String(Math.min(1, Math.max(0, Number(drawdown) / Number(limit))));
}

/** 보유 한 줄(원화, 시세가 있다). */
export function holding(symbol: string, overrides: Partial<HoldingLine> = {}): HoldingLine {
  const line: HoldingLine = {
    symbol,
    market: "kr",
    currency: "KRW",
    quantity: "5",
    average_price: "100015",
    last_price: "95000",
    value: "475000",
    pnl: "-25075",
    trend: null,
    ...overrides,
  };
  if (!("trend" in overrides)) line.trend = line.pnl === null ? null : trendOf(line.pnl);
  return line;
}

/** 계좌 응답: 원화 · 달러 현금과 평가액, 보유 `holdings`. 원화 낙폭 · 한도 · 비율 · 오늘 손익은 고를 수 있다. */
export function account(
  holdings: HoldingLine[] = [],
  krw: {
    drawdown?: string;
    limit?: string | null;
    ratio?: string | null;
    total?: string;
    dayPnl?: string;
    dayTrend?: Trend;
  } = {},
): AccountReply {
  const limit = krw.limit === undefined ? "20" : krw.limit;
  const drawdown = krw.drawdown ?? "0.25";
  const dayPnl = krw.dayPnl ?? "-25075";
  return {
    account: "paper",
    cash: [
      { currency: "KRW", available: "9499925", held: "0", unsettled: "0" },
      { currency: "USD", available: "10000", held: "0", unsettled: "0" },
    ],
    holdings,
    equity: [
      {
        currency: "KRW",
        total: krw.total ?? "9974925",
        day_start: "10000000",
        day_pnl: dayPnl,
        day_trend: krw.dayTrend ?? trendOf(dayPnl),
        peak: "10000000",
        drawdown_pct: drawdown,
        drawdown_limit_pct: limit,
        drawdown_ratio: krw.ratio === undefined ? ratioOf(drawdown, limit) : krw.ratio,
      },
      {
        currency: "USD",
        total: "10000",
        day_start: "10000",
        day_pnl: "0",
        day_trend: "flat",
        peak: "10000",
        drawdown_pct: "0",
        drawdown_limit_pct: limit,
        drawdown_ratio: ratioOf("0", limit),
      },
    ],
  };
}
