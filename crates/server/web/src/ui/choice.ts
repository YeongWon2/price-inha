// 둘 중 하나를 고르는 단추 줄(작업 2026-12-10-ui-principles): 승인 카드(사무실 · 폰 · 규칙)가 쓴다.
// 관리 화면 첫 화면 묶음을 가볍게 두려고 공통 부품(parts.ts)과 따로 둔다.
import "./choice.css";

/**
 * 둘 중 하나를 고르는 단추 줄(`.ui-choice`, 작업 2026-12-10-ui-principles): 닫는 쪽(테두리 단추)이 왼쪽,
 * 정하는 쪽(강조 단추)이 오른쪽. 두 단추는 폭을 나눠 같게 채운다. 넘긴 단추의 종류(`data-kind`)를 맞춰 준다.
 */
export function choiceRow(close: HTMLButtonElement, decide: HTMLButtonElement): HTMLElement {
  for (const [node, kind] of [
    [close, "default"],
    [decide, "accent"],
  ] as const) {
    node.classList.add("ui-button");
    node.dataset.kind = kind;
  }
  const row = document.createElement("div");
  row.className = "ui-choice";
  row.append(close, decide);
  return row;
}
