// 화면 안 확인 창(작업 2026-12-10-ui-principles): 되돌리기 어려운 일을 브라우저 기본 창(window.confirm) 대신
// 이 창으로 묻는다. 버튼은 왼쪽 "닫기", 오른쪽 결과 동사(누른 단추와 같은 글). 닫기 · Esc · 바깥 누르기는
// 아니오, 결과 동사는 예. 답하면 창을 지운다. 글은 모두 글자(`textContent`)로 넣는다.
import { button } from "./parts";
import "./dialog.css";

/** 확인 창에 보일 것. */
export interface ConfirmAsk {
  /** 제목(질문 한 줄, 예: "전체 정지할까요?"). */
  title: string;
  /** 무엇이 일어나는지 설명(줄바꿈 `\n`은 줄로 보인다). */
  body: string;
  /** 오른쪽 결과 동사 단추 글(예: "전체 정지"). */
  action: string;
  /** 결과가 위험한 일이면 위험 단추 모양. */
  danger?: boolean;
}

let opened = 0;

/** 확인 창을 띄우고 답(예 `true` · 아니오 `false`)을 돌려준다. */
export function confirmAction(ask: ConfirmAsk): Promise<boolean> {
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
    const finish = (answer: boolean): void => {
      document.removeEventListener("keydown", onKey, true);
      back.remove();
      before?.focus();
      resolve(answer);
    };
    const onKey = (event: KeyboardEvent): void => {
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
