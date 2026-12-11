// 근거 카드 글을 서버가 정해 보낸다(작업 2026-12-11-basis-card-text 1-12 · 1-13): 화면은 서버가 보낸 줄 글
// (`direction_text` · `confidence_text` · `horizon_text` · `reason_text` · `decision_text` · `votes_text` ·
// `sources_text`)을 그대로 그리고, 코드(`bull` · `mid` 등)로 글을 고르지 않는다. 일부러 화면 표와 다른 글을 보내
// 서버 글이 그대로 보이는지 본다.
import { describe, expect, it } from "vitest";
import { readBasisCard } from "../../web/src/ui/basis-card";
import { renderBasisCard } from "../../web/src/ui/basis-card-view";

function pick<T extends Element>(root: ParentNode, selector: string): T {
  const found = root.querySelector<T>(selector);
  expect(found, selector).not.toBeNull();
  return found as T;
}

/** 서버 글이 화면 표의 글과 다른 근거 칸. */
function serverWorded(): Record<string, unknown> {
  return {
    opinions: [
      {
        agent: "strategy",
        name: "전략 담당",
        score: 80,
        direction: "bull",
        direction_text: "서버 강세",
        confidence: "high",
        confidence_text: "서버 높음",
        confidence_level: 2,
        reason: "실적",
        reason_text: "서버 이유",
        horizon_days: 20,
        horizon_text: "서버 기간 20",
        abstained: false,
      },
    ],
    leader: { decision: "buy", decision_text: "서버 사기", summary: "요약", flip_condition: "조건" },
    votes: { bull: 1, bear: 0, neutral: 0, abstain: 0 },
    votes_text: "서버 찬반 글",
    sources: [{ name: "시세", known_at: 1 }],
    sources_text: "서버 자료 글",
  };
}

function draw(wire: unknown): HTMLElement {
  const node = renderBasisCard(readBasisCard(wire));
  document.body.replaceChildren(node);
  return node;
}

describe("근거 카드 서버 글", () => {
  it("담당 줄에 서버 글이 그대로 보인다", () => {
    // 검증: 1-12
    const card = draw(serverWorded());
    const row = pick<HTMLElement>(card, '[data-agent="strategy"]');
    expect(pick(row, '[data-part="direction"]').textContent).toBe("서버 강세");
    const meter = pick<HTMLElement>(row, '[data-part="confidence"]');
    expect(meter.getAttribute("aria-label")).toContain("서버 높음");
    expect(meter.getAttribute("aria-valuenow")).toBe("2");
    expect(pick(row, '[data-part="reason"]').textContent).toBe("서버 이유");
    expect(pick(row, '[data-part="horizon"]').textContent).toBe("서버 기간 20");
  });

  it("팀장 칸 · 찬반 수 · 자료 줄에 서버 글이 그대로 보인다", () => {
    // 검증: 1-13
    const card = draw(serverWorded());
    expect(pick(card, '[data-role="votes"]').textContent).toContain("서버 찬반 글");
    const leader = pick<HTMLElement>(card, '[data-role="leader"]');
    expect(pick(leader, '[data-part="decision"]').textContent).toContain("서버 사기");
    expect(pick(card, '[data-role="sources"]').textContent).toContain("서버 자료 글");
  });
});
