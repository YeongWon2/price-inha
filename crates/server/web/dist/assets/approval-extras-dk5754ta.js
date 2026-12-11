// src/ui/approval-extras.ts
function isObject(value) {
	return typeof value === "object" && value !== null && !Array.isArray(value);
}
function filled(value) {
	return typeof value === "string" && value.trim() !== "";
}
/** 승인 카드 몸통(모양이 틀린 칸은 없는 것으로 본다)에서 서버 보강 글을 꺼낸다. */
function extrasLines(wire) {
	const body = isObject(wire) ? wire : {};
	const list = Array.isArray(body.clamps) ? body.clamps : [];
	return {
		votes: filled(body.votes_text) ? body.votes_text : null,
		clamps: list.flatMap((c) => isObject(c) && filled(c.text) ? [c.text] : [])
	};
}
function line(name, label, text) {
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
function renderApprovalExtras(box, wire) {
	if (!box) return;
	const lines = extrasLines(wire);
	const nodes = [];
	if (lines.votes !== null) nodes.push(line("votes", "담당 투표", lines.votes));
	for (const clamp of lines.clamps) nodes.push(line("clamp", "한도 적용", clamp));
	box.replaceChildren(...nodes);
	box.hidden = nodes.length === 0;
}
export { renderApprovalExtras as t };
