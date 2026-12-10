/* empty css                */
// src/ui/choice.ts
/**
* 둘 중 하나를 고르는 단추 줄(`.ui-choice`, 작업 2026-12-10-ui-principles): 닫는 쪽(테두리 단추)이 왼쪽,
* 정하는 쪽(강조 단추)이 오른쪽. 두 단추는 폭을 나눠 같게 채운다. 넘긴 단추의 종류(`data-kind`)를 맞춰 준다.
*/
function choiceRow(close, decide) {
	for (const [node, kind] of [[close, "default"], [decide, "accent"]]) {
		node.classList.add("ui-button");
		node.dataset.kind = kind;
	}
	const row = document.createElement("div");
	row.className = "ui-choice";
	row.append(close, decide);
	return row;
}
export { choiceRow as t };
