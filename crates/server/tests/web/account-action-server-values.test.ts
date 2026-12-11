// 계좌 화면 팀 카드의 다시 시작 · 전체 정지 거절 글이 서버 안내를 따른다(작업 2026-12-11-team-action-types,
// 1-5 · 1-6): 거절되면 서버가 보낸 안내 글(`message`)을 그대로 보이고, 까닭 글자(`error`)로 글을 다시 고르지 않는다.
// 화면은 이 결과 글을 결과 · 오류 줄에 그대로 넣는다(account/screen.ts).
import { describe, expect, it } from "vitest";
import { restartResult, restartText, stopResult, stopText } from "../../web/src/account/model";

describe("계좌 화면 팀 카드 · 거절 안내", () => {
  it("전체 정지가 거절되면 서버가 보낸 안내 글이 그대로 보인다", () => {
    // 검증: 1-5
    const text = stopText(stopResult(409, { error: "already_stopped", message: "서버가 정한 안내 글" }));
    expect(text).toBe("전체 정지하지 못했어요 — 서버가 정한 안내 글");
  });

  it("다시 시작이나 전체 정지가 거절됐는데 서버 안내 글이 없으면 '서버가 받지 않았어요'가 보인다", () => {
    // 검증: 1-6
    expect(restartText(restartResult(409, { error: "not_stopped" }))).toBe(
      "다시 시작하지 못했어요 — 서버가 받지 않았어요",
    );
    expect(stopText(stopResult(409, { error: "already_stopped" }))).toBe(
      "전체 정지하지 못했어요 — 서버가 받지 않았어요",
    );
  });
});
