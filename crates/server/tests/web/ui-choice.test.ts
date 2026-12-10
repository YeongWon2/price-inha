// 승인 카드의 두 단추(작업 2026-12-10-ui-principles 1-1 · 1-2): 사무실 · 폰 · 규칙 세 곳 모두
// 닫는 쪽(거절)이 왼쪽, 정하는 쪽(승인)이 오른쪽이고, 승인만 강조색으로 채운 단추(공통 부품 `data-kind="accent"`),
// 거절은 테두리 단추(`data-kind="default"`)다. 두 단추는 공통 줄(`.ui-choice`) 안에 같이 있다.
import { describe, expect, it, vi } from "vitest";
import { applyApproval, type FetchLike } from "../../web/src/office/approval";
import { proposalRows } from "../../web/src/rules/model";
import { renderProposals } from "../../web/src/rules/view";
import { proposal, proposalsOf } from "./rules-fixture";

const PHONE = import.meta.glob<string>("../../web/phone/index.html", { query: "?raw", import: "default", eager: true });

/** 두 단추 줄에서 [왼쪽, 오른쪽]의 (하는 일, 종류). */
function pair(row: Element | null, attr: "verb" | "action"): [string | undefined, string | undefined][] {
  expect(row, "두 단추 줄(.ui-choice)").not.toBeNull();
  const buttons = [...(row as Element).querySelectorAll<HTMLButtonElement>("button")];
  return buttons.map((b) => [b.dataset[attr], b.dataset.kind]);
}

const EXPECT_VERB = [
  ["reject", "default"],
  ["approve", "accent"],
];

describe("승인 카드 단추 자리와 색", () => {
  it("사무실: 거절(테두리) 왼쪽 · 승인(강조) 오른쪽", () => {
    document.body.innerHTML = '<section id="approvals"></section>';
    const root = document.getElementById("approvals") as HTMLElement;
    const fetcher = vi.fn<FetchLike>(async () => new Response("{}", { status: 404 }));
    applyApproval(root, { number: "ab12", summary: "삼성전자 10주 사기", short_code: "a1b2c3", status: "pending" }, fetcher);
    const row = root.querySelector(".approval-card .ui-choice");
    expect(pair(row, "verb")).toEqual(EXPECT_VERB);
    for (const b of row?.querySelectorAll("button") ?? []) expect(b.classList.contains("ui-button"), "공통 단추").toBe(true);
  });

  it("폰: 거절(테두리) 왼쪽 · 승인(강조) 오른쪽", () => {
    const html = Object.values(PHONE)[0];
    const doc = new DOMParser().parseFromString(html, "text/html");
    const row = doc.querySelector('[data-card="approval"] .ui-choice');
    expect(pair(row, "action")).toEqual([
      ["reject", "default"],
      ["approve", "accent"],
    ]);
    for (const b of row?.querySelectorAll("button") ?? []) expect(b.classList.contains("ui-button"), "공통 단추").toBe(true);
  });

  it("규칙: 개선안의 거절(테두리) 왼쪽 · 승인(강조) 오른쪽", () => {
    const rows = proposalRows(proposalsOf(proposal(3, "proposed", "1", "1.5")));
    const list = renderProposals(rows, new Map());
    const row = list.querySelector('[data-proposal="3"] .ui-choice');
    expect(pair(row, "action")).toEqual([
      ["reject", "default"],
      ["approve", "accent"],
    ]);
  });
});
