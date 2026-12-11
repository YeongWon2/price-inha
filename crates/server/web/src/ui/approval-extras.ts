// 승인 카드 보강(server 50차 · C24 · R4-4 · V55): 주문 승인 카드(폰 · 사무실)에 담당 투표 수와 한도 적용 전 → 후를
// 보인다. 두 칸은 서버가 요청의 summary에서 꺼내 준 것(보여 주기용)이고, 승인 지문 · 잠금 규칙과는 상관없다.
// (server 90차 · 결정 42) 줄 글은 서버가 정해 보낸다(`votes_text` · `clamps[].text`). 화면은 글을 만들지 않고 그대로 그린다.
// 글은 모두 글자(textContent)로 넣는다.
//
// 모양(시험이 고르는 표시): 자리 `[data-part="extras"]` 안에 투표 줄 `[data-part="votes"]`
// ("담당 투표 " + 서버 투표 글)과 한도 줄 `[data-part="clamp"]`("한도 적용 " + 서버 한도 글).
// 두 글이 다 없으면 자리를 숨긴다.
import "./approval-extras.css";

/** 승인 카드 보강 글. */
export interface ExtrasLines {
  /** 서버 투표 글, 없으면 `null`. */
  votes: string | null;
  /** 서버 한도 줄 글들(적용한 순서). */
  clamps: string[];
}

type Wire = Record<string, unknown>;

function isObject(value: unknown): value is Wire {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function filled(value: unknown): value is string {
  return typeof value === "string" && value.trim() !== "";
}

/** 승인 카드 몸통(모양이 틀린 칸은 없는 것으로 본다)에서 서버 보강 글을 꺼낸다. */
export function extrasLines(wire: unknown): ExtrasLines {
  const body = isObject(wire) ? wire : {};
  const list: unknown[] = Array.isArray(body.clamps) ? body.clamps : [];
  return {
    votes: filled(body.votes_text) ? body.votes_text : null,
    clamps: list.flatMap((c) => (isObject(c) && filled(c.text) ? [c.text] : [])),
  };
}

function line(name: string, label: string, text: string): HTMLElement {
  const node = document.createElement("p");
  node.className = "approval-extra";
  node.dataset.part = name;
  const head = document.createElement("span");
  head.className = "approval-extra-label";
  head.textContent = label;
  node.append(head, " ", text);
  return node;
}

/** 자리에 보강 글을 그린다(앞의 것은 지운다). 보일 것이 없으면 자리를 숨긴다. */
export function renderApprovalExtras(box: HTMLElement | null, wire: unknown): void {
  if (!box) return;
  const lines = extrasLines(wire);
  const nodes: HTMLElement[] = [];
  if (lines.votes !== null) nodes.push(line("votes", "담당 투표", lines.votes));
  for (const clamp of lines.clamps) nodes.push(line("clamp", "한도 적용", clamp));
  box.replaceChildren(...nodes);
  box.hidden = nodes.length === 0;
}
