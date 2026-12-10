/* empty css               */
// src/ui/call.ts
/** 읽기 실패 글(E57): 상황 · 이유 · 해결 순서의 해요체(작업 2026-12-10-ui-principles). 공통 부품과 같은 글. */
var LOAD_FAILED = "자료를 불러오지 못했어요. 서버와 연결이 끊겼거나 잠시 답하지 않아요. 다시 시도를 눌러 주세요.";
/** 같은 출처 경로를 부른다(`GET` · `POST` · (39차) `DELETE`). 몸통을 JSON으로 읽고, 읽을 수 없으면 `null`. */
async function call(method, url, body) {
	const init = {
		method,
		credentials: "same-origin",
		cache: "no-store"
	};
	if (body !== void 0) {
		init.headers = { "Content-Type": "application/json" };
		init.body = JSON.stringify(body);
	}
	const reply = await fetch(url, init);
	let parsed = null;
	try {
		parsed = await reply.json();
	} catch {
		parsed = null;
	}
	return {
		status: reply.status,
		ok: reply.ok,
		body: parsed
	};
}
/** 태그 · 클래스 · 글로 요소 하나. 글은 글자(`textContent`)로 넣는다. */
function el(tag, className, text) {
	const node = document.createElement(tag);
	if (className) node.className = className;
	if (text !== void 0) node.textContent = text;
	return node;
}
// src/ui/parts.ts
/** 불러오는 중 줄의 기본 글. */
var LOADING_TEXT = "불러오는 중";
/** 태그 이름 · 클래스 · 글자로 요소 하나. */
function make(tag, className, text) {
	const node = document.createElement(tag);
	node.className = className;
	if (text !== void 0) node.textContent = text;
	return node;
}
/** 단추 `<button type="button" data-kind=…>`(종류를 안 주면 `default`). */
function button(label, kind = "default") {
	const node = make("button", "ui-button", label);
	node.type = "button";
	node.dataset.kind = kind;
	return node;
}
/** 상태 배지 `<span data-tone=…>`(상태를 안 주면 `neutral`). */
function badge(text, tone = "neutral") {
	const node = make("span", "ui-badge", text);
	node.dataset.tone = tone;
	return node;
}
/** 카드 `<section>`: 첫 자식이 제목(`h2`)이고 그 뒤에 `body`가 차례로 붙는다. */
function card(title, ...body) {
	const node = make("section", "ui-card");
	node.append(make("h2", "ui-card-title", title), ...body);
	return node;
}
/** 표: 머리 칸은 `thead th[scope=col]`, 줄은 `tbody tr td`. */
function table(columns, rows) {
	const node = make("table", "ui-table");
	const headRow = document.createElement("tr");
	for (const column of columns) {
		const th = document.createElement("th");
		th.scope = "col";
		th.textContent = column;
		headRow.append(th);
	}
	node.createTHead().append(headRow);
	const tbody = node.createTBody();
	for (const row of rows) {
		const tr = tbody.insertRow();
		for (const cell of row) tr.insertCell().textContent = cell;
	}
	return node;
}
/** 입력 칸: `label[for=id]`과 그 `input#id`(종류를 안 주면 `text`)를 담은 묶음. */
function field(label, id, type = "text") {
	const node = make("div", "ui-field");
	const caption = make("label", "ui-field-label", label);
	caption.htmlFor = id;
	const input = make("input", "ui-input");
	input.id = id;
	input.type = type;
	node.append(caption, input);
	return node;
}
/** 빈 상태 줄(`role="status"`, 예: "준비 중"). */
function emptyState(text) {
	const node = make("p", "ui-empty", text);
	node.setAttribute("role", "status");
	return node;
}
/** 불러오는 중 줄(`role="status"`, `aria-busy="true"`). */
function loading(text = LOADING_TEXT) {
	const node = make("p", "ui-loading", text);
	node.setAttribute("role", "status");
	node.setAttribute("aria-busy", "true");
	return node;
}
/** 오류 줄(`role="alert"`). */
function errorLine(text) {
	const node = make("p", "ui-error", text);
	node.setAttribute("role", "alert");
	return node;
}
/**
* 둘 중 하나를 고르는 단추 줄(`.ui-choice`, 작업 2026-12-10-ui-principles): 닫는 쪽(테두리 단추)이 왼쪽,
* 정하는 쪽(강조 단추)이 오른쪽. 두 단추는 폭을 나눠 같게 채운다. 넘긴 단추의 종류(`data-kind`)를 맞춰 준다.
*/
function choiceRow(close, decide) {
	for (const [node, kind] of [[close, "default"], [decide, "accent"]]) {
		node.classList.add("ui-button");
		node.dataset.kind = kind;
	}
	const row = make("div", "ui-choice");
	row.append(close, decide);
	return row;
}
/**
* 불러오기 실패 안내(`[data-role="load-failed"]`): 상황 · 이유 · 해결 문장(`role="alert"`)과
* `button[data-action="retry"]` "다시 시도". 누르면 `onRetry`를 부른다.
*/
function loadFailed(onRetry, text = LOAD_FAILED) {
	const box = make("div", "ui-load-failed");
	box.dataset.role = "load-failed";
	const retry = button("다시 시도");
	retry.dataset.action = "retry";
	retry.addEventListener("click", () => onRetry());
	box.append(errorLine(text), retry);
	return box;
}
export { emptyState as a, loadFailed as c, LOAD_FAILED as d, call as f, choiceRow as i, loading as l, button as n, errorLine as o, el as p, card as r, field as s, badge as t, table as u };
