// 되돌리기 어려운 일의 확인 창(작업 2026-12-10-ui-principles 1-4 · 1-5 · 1-6): 계좌의 전체 정지 · 다시 시작,
// 템플릿의 실전 운용 시작 · 실전 운용 멈추기는 브라우저 기본 창(window.confirm)이 아니라 화면 안 확인 창
// (`[role="dialog"][data-role="confirm"]`)으로 묻는다. 버튼은 왼쪽 "닫기", 오른쪽 누른 단추와 같은 결과 동사.
// 닫기를 누르면 서버에 아무 요청도 보내지 않고 창만 닫힌다.
import { afterEach, describe, expect, it, vi } from "vitest";
import { mountAccount } from "../../web/src/account/screen";
import { mountTemplates } from "../../web/src/templates/screen";
import type { TemplatesReply } from "../../web/src/templates/model";
import { account, team } from "./account-fixture";
import { replyWith, swingEntry } from "./template-fixture";

interface Sent {
  method: string;
  path: string;
}

/** 읽기는 정해 둔 답, 쓰기(POST)는 적어 두고 200. */
function fakeServer(reads: Record<string, unknown>): { sent: Sent[]; fetch: ReturnType<typeof vi.fn> } {
  const sent: Sent[] = [];
  const fetch = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
    const method = (init?.method ?? "GET").toUpperCase();
    const path = new URL(String(input), "http://local.test").pathname;
    sent.push({ method, path });
    const json = (status: number, value: unknown) =>
      new Response(JSON.stringify(value), { status, headers: { "Content-Type": "application/json" } });
    if (method === "GET" && path in reads) return json(200, reads[path]);
    if (method === "GET" && path.startsWith("/api/approvals/")) {
      return json(200, { number: "AP-7", summary: "실전 승격", fingerprint: "f".repeat(64), short_code: "ffffff", status: "pending" });
    }
    if (method === "POST") return json(200, { state: "full_stop", result: "approved" });
    return json(404, { error: "not_found" });
  });
  return { sent, fetch };
}

class FakeSocket extends EventTarget {
  readyState = 0;
  onopen = null;
  onmessage = null;
  onclose = null;
  onerror = null;
  send(): void {}
  close(): void {}
}

async function settle(): Promise<void> {
  for (let i = 0; i < 20; i++) await new Promise((resolve) => setTimeout(resolve, 0));
}

interface Case {
  name: string;
  trigger: string;
  label: string;
  open: () => Promise<{ main: HTMLElement; sent: Sent[] }>;
}

async function openAccount(state: string): Promise<{ main: HTMLElement; sent: Sent[] }> {
  const server = fakeServer({ "/api/team": team(state, "trade"), "/api/account": account() });
  vi.stubGlobal("fetch", server.fetch);
  vi.stubGlobal("WebSocket", FakeSocket);
  document.body.innerHTML = '<div id="menu"></div><main id="screen"><h1>계좌</h1></main>';
  const main = document.getElementById("screen") as HTMLElement;
  await mountAccount(main);
  await settle();
  return { main, sent: server.sent };
}

async function openTemplates(view: TemplatesReply): Promise<{ main: HTMLElement; sent: Sent[] }> {
  const server = fakeServer({ "/api/templates/current": view });
  vi.stubGlobal("fetch", server.fetch);
  document.body.innerHTML = '<div id="menu"></div><main id="screen"><h1>템플릿</h1></main>';
  const main = document.getElementById("screen") as HTMLElement;
  await mountTemplates(main);
  await settle();
  return { main, sent: server.sent };
}

const CASES: Case[] = [
  { name: "계좌 · 전체 정지", trigger: 'button[data-action="stop"]', label: "전체 정지", open: () => openAccount("operating") },
  { name: "계좌 · 다시 시작", trigger: 'button[data-action="restart"]', label: "다시 시작", open: () => openAccount("full_stop") },
  {
    name: "템플릿 · 실전 운용 시작",
    trigger: 'button[data-action="promote"]',
    label: "실전 운용 시작",
    open: () => openTemplates(replyWith(swingEntry(1, "promotion_pending"))),
  },
  {
    name: "템플릿 · 실전 운용 멈추기",
    trigger: 'button[data-action="stop"]',
    label: "실전 운용 멈추기",
    open: () => openTemplates(replyWith(swingEntry(1, "live"))),
  },
];

function writes(sent: Sent[]): Sent[] {
  return sent.filter((s) => s.method === "POST" && s.path !== "/api/session");
}

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

describe("화면 안 확인 창", () => {
  for (const c of CASES) {
    it(`${c.name}: 기본 확인 창 없이 화면 안 확인 창이 뜨고 버튼은 [닫기][${c.label}]`, async () => {
      const native = vi.fn(() => true);
      vi.stubGlobal("confirm", native);
      const { main } = await c.open();
      const trigger = main.querySelector<HTMLButtonElement>(c.trigger);
      expect(trigger, c.trigger).not.toBeNull();
      expect(trigger?.textContent?.trim(), "누르는 단추 글").toBe(c.label);
      trigger?.click();
      await settle();
      expect(native, "window.confirm을 부르지 않는다").not.toHaveBeenCalled();
      const dialog = document.querySelector<HTMLElement>('[role="dialog"][data-role="confirm"]');
      expect(dialog, "화면 안 확인 창").not.toBeNull();
      expect(dialog?.getAttribute("aria-modal")).toBe("true");
      const buttons = [...(dialog?.querySelectorAll<HTMLButtonElement>("button") ?? [])];
      expect(buttons.map((b) => b.textContent?.trim())).toEqual(["닫기", c.label]);
      expect(buttons.map((b) => b.dataset.answer)).toEqual(["close", "confirm"]);
    });

    it(`${c.name}: 닫기를 누르면 요청 없이 창만 닫히고, 결과 동사를 누르면 보낸다`, async () => {
      vi.stubGlobal("confirm", vi.fn(() => true));
      const { main, sent } = await c.open();
      main.querySelector<HTMLButtonElement>(c.trigger)?.click();
      await settle();
      document.querySelector<HTMLButtonElement>('[data-role="confirm"] button[data-answer="close"]')?.click();
      await settle();
      expect(document.querySelector('[data-role="confirm"]'), "창이 닫힌다").toBeNull();
      expect(writes(sent), "닫기는 아무것도 보내지 않는다").toEqual([]);

      main.querySelector<HTMLButtonElement>(c.trigger)?.click();
      await settle();
      document.querySelector<HTMLButtonElement>('[data-role="confirm"] button[data-answer="confirm"]')?.click();
      await settle();
      expect(document.querySelector('[data-role="confirm"]'), "보낸 뒤 창이 닫힌다").toBeNull();
      expect(writes(sent).length, "결과 동사는 한 번 보낸다").toBe(1);
    });
  }
});
