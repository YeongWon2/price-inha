// 템플릿 화면의 값 저장 거절 글이 서버 안내를 따른다(작업 2026-12-11-template-save-types, 1-6 · 1-7): 거절되면
// 서버가 보낸 안내 글(`message`)을 그대로 보이고, 상태 번호로 글을 다시 고르지 않는다. 화면은 이 결과 글을
// 결과 줄에 그대로 넣는다(templates/screen.ts).
import { describe, expect, it } from "vitest";
import { type FieldRow, saveMessage } from "../../web/src/templates/model";

const ROWS: FieldRow[] = [
  { key: "risk_per_trade_pct", label: "1회 위험 비율", value: "1%", cap: "상한 2%", locked: false, adjustable: true },
];

describe("템플릿 화면 값 저장 · 거절 안내", () => {
  it("값 저장이 거절되면 서버가 보낸 안내 글이 그대로 보인다", () => {
    // 검증: 1-6
    const locked = saveMessage({ status: 409, body: { error: "locked", message: "서버가 정한 잠김 글" } }, ROWS);
    expect(locked).toEqual({ kind: "locked", text: "서버가 정한 잠김 글" });
    const invalid = saveMessage({ status: 400, body: { error: "invalid_input", message: "서버가 정한 읽기 글" } }, ROWS);
    expect(invalid).toEqual({ kind: "failed", text: "서버가 정한 읽기 글" });
    const missing = saveMessage({ status: 404, body: { error: "not_found", message: "서버가 정한 없음 글" } }, ROWS);
    expect(missing).toEqual({ kind: "failed", text: "서버가 정한 없음 글" });
    const over = saveMessage(
      { status: 400, body: { error: "over_cap", fields: ["risk_per_trade_pct"], message: "서버가 정한 상한 글" } },
      ROWS,
    );
    expect(over).toEqual({
      kind: "over_cap",
      text: "서버가 정한 상한 글",
      fields: [{ key: "risk_per_trade_pct", text: "상한 2%" }],
    });
  });

  it("값 저장이 거절됐는데 서버 안내 글이 없으면 '저장하지 못했어요. 잠시 뒤 다시 시도해 주세요.'가 보인다", () => {
    // 검증: 1-7
    const fallback = "저장하지 못했어요. 잠시 뒤 다시 시도해 주세요.";
    expect(saveMessage({ status: 409, body: { error: "locked" } }, ROWS).text).toBe(fallback);
    expect(saveMessage({ status: 400, body: { error: "invalid_input" } }, ROWS).text).toBe(fallback);
    expect(saveMessage({ status: 500, body: { error: "internal" } }, ROWS).text).toBe(fallback);
  });
});
