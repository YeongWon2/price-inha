// 계좌 화면은 서버가 계산한 낙폭 비율 · 오름내림을 그대로 쓴다 — 화면에서 다시 세지 않는다
// (작업 2026-12-11-account-types 1-7 · 1-8 · 1-9). 시험 응답은 일부러 서버 값과 화면 셈이 어긋나게 둔다.
import { describe, expect, it } from "vitest";
import { renderAccount, renderHoldings } from "../../web/src/account/view";
import { account, holding } from "./account-fixture";

describe("계좌 화면 · 서버가 보낸 판정", () => {
  it("낙폭 막대는 서버가 보낸 비율만큼 채워진다", () => {
    // 검증: 1-7
    const card = renderAccount(account([], { drawdown: "5", limit: "20", ratio: "0.4" }));
    const bar = card.querySelector('[data-currency="KRW"] [data-role="drawdown-bar"]');
    expect(bar?.getAttribute("data-ratio")).toBe("0.4");
    expect(bar?.getAttribute("aria-valuenow")).toBe("40");
  });

  it("오늘 손익의 빛깔은 서버가 보낸 오름내림을 따른다", () => {
    // 검증: 1-8
    const card = renderAccount(account([], { dayPnl: "-25075", dayTrend: "up" }));
    const dayPnl = card.querySelector('[data-currency="KRW"] [data-role="day-pnl"]');
    expect(dayPnl?.getAttribute("data-trend")).toBe("up");
  });

  it("보유 표의 손익 빛깔은 서버가 보낸 오름내림을 따른다", () => {
    // 검증: 1-9
    const table = renderHoldings(account([holding("000660", { pnl: "-25075", trend: "up" })]));
    const row = table.querySelector('tr[data-symbol="000660"]');
    expect(row?.querySelector('[data-trend="up"]')).not.toBeNull();
    expect(row?.querySelector('[data-trend="down"]')).toBeNull();
  });
});
