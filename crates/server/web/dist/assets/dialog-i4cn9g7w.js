import { n as button } from "./parts-m2b5ee31.js";
// src/ui/dialog.ts
var opened = 0;
/** 확인 창을 띄우고 답(예 `true` · 아니오 `false`)을 돌려준다. */
function confirmAction(ask) {
	return new Promise((resolve) => {
		const back = document.createElement("div");
		back.className = "ui-dialog-back";
		const box = document.createElement("div");
		box.className = "ui-dialog";
		box.dataset.role = "confirm";
		box.setAttribute("role", "dialog");
		box.setAttribute("aria-modal", "true");
		const id = `ui-dialog-title-${++opened}`;
		box.setAttribute("aria-labelledby", id);
		const title = document.createElement("h2");
		title.className = "ui-dialog-title";
		title.id = id;
		title.textContent = ask.title;
		const body = document.createElement("div");
		body.className = "ui-dialog-body";
		for (const line of ask.body.split("\n").filter((l) => l.trim() !== "")) {
			const p = document.createElement("p");
			p.textContent = line;
			body.append(p);
		}
		const close = button("닫기");
		close.dataset.answer = "close";
		const decide = button(ask.action, ask.danger ? "danger" : "accent");
		decide.dataset.answer = "confirm";
		const row = document.createElement("div");
		row.className = "ui-dialog-actions";
		row.append(close, decide);
		box.append(title, body, row);
		back.append(box);
		const before = document.activeElement instanceof HTMLElement ? document.activeElement : null;
		const finish = (answer) => {
			document.removeEventListener("keydown", onKey, true);
			back.remove();
			before?.focus();
			resolve(answer);
		};
		const onKey = (event) => {
			if (event.key === "Escape") {
				event.preventDefault();
				finish(false);
			}
		};
		close.addEventListener("click", () => finish(false));
		decide.addEventListener("click", () => finish(true));
		back.addEventListener("click", (event) => {
			if (event.target === back) finish(false);
		});
		document.addEventListener("keydown", onKey, true);
		document.body.append(back);
		close.focus();
	});
}
export { confirmAction as t };
