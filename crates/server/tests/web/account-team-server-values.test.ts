// 계좌 화면 팀 카드가 서버 판정을 따른다(작업 2026-12-11-team-types, 1-4 ~ 1-6): "전체 정지" · "다시 시작" 단추를
// 띄울지는 응답의 `can_stop` · `can_restart`가 정하고, 화면은 상태 글자로 다시 판정하지 않는다.
// 상태 글자와 판정을 일부러 어긋나게 줘서 화면이 판정만 따르는지 본다.
import { afterEach, describe, expect, it } from "vitest";
import type { TeamReply } from "../../web/src/account/model";
import { renderTeam } from "../../web/src/account/view";

/** 팀 상태 응답: 상태 글자와 서버 판정을 따로 준다. */
function reply(state: TeamReply["state"], can_stop: boolean, can_restart: boolean): TeamReply {
  return { state, plan: null, reason: null, notice: null, stop_cause: null, can_stop, can_restart };
}

/** 팀 카드를 정지 단추 처리와 함께 그려 붙인다. */
function draw(team: TeamReply): HTMLElement {
  const node = renderTeam(team, () => {}, () => {});
  document.body.append(node);
  return node;
}

afterEach(() => {
  document.body.innerHTML = "";
});

describe("계좌 화면 팀 카드 · 서버 판정", () => {
  it("서버가 전체 정지할 수 있다고 하면 '전체 정지' 단추가 보인다", () => {
    // 검증: 1-4
    const card = draw(reply("full_stop", true, false));
    expect(card.querySelectorAll('button[data-action="stop"]').length).toBe(1);
    expect(card.querySelector('button[data-action="restart"]')).toBeNull();
  });

  it("서버가 다시 시작할 수 있다고 하면 '다시 시작' 단추가 보인다", () => {
    // 검증: 1-5
    const card = draw(reply("operating", false, true));
    expect(card.querySelectorAll('button[data-action="restart"]').length).toBe(1);
    expect(card.querySelector('button[data-action="stop"]')).toBeNull();
  });

  it("서버가 둘 다 할 수 없다고 하면 두 단추가 다 보이지 않는다", () => {
    // 검증: 1-6
    for (const state of ["full_stop", "operating"] as const) {
      document.body.innerHTML = "";
      const card = draw(reply(state, false, false));
      expect(card.querySelector('button[data-action="stop"]'), state).toBeNull();
      expect(card.querySelector('button[data-action="restart"]'), state).toBeNull();
    }
  });
});
