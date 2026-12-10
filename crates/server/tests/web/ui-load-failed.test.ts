// 불러오기 실패 안내(작업 2026-12-10-ui-principles 1-7 · 1-8): 관리 화면(계좌 · 템플릿 · 규칙 · 기록)이 자료를
// 읽지 못하면 공통 안내(`[data-role="load-failed"]`)가 상황 · 이유 · 해결 순서의 해요체 문장(`role="alert"`)과
// "다시 시도" 버튼을 보인다. 다시 시도해 성공하면 안내가 사라진다.
import { afterEach, describe, expect, it, vi } from "vitest";
import { mountAccount } from "../../web/src/account/screen";
import { mountHistory } from "../../web/src/history/screen";
import { mountRules } from "../../web/src/rules/screen";
import { mountTemplates } from "../../web/src/templates/screen";
import { account, team } from "./account-fixture";
import { replyWith, swingEntry } from "./template-fixture";

/** 읽기를 모두 500으로 답하다가 `ok`를 켜면 정해 둔 답을 낸다. */
class FlakyServer {
  ok = false;
  constructor(private reads: Record<string, unknown>) {}
  readonly fetch = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
    const method = (init?.method ?? "GET").toUpperCase();
    const path = new URL(String(input), "http://local.test").pathname;
    const json = (status: number, value: unknown) =>
      new Response(JSON.stringify(value), { status, headers: { "Content-Type": "application/json" } });
    if (method === "POST" && path === "/api/session") return json(200, {});
    if (!this.ok) return json(500, { error: "internal" });
    if (path in this.reads) return json(200, this.reads[path]);
    return json(404, { error: "not_found" });
  });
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
  for (let i = 0; i < 30; i++) await new Promise((resolve) => setTimeout(resolve, 0));
}

type Mount = (main: HTMLElement) => Promise<void>;

async function open(mount: Mount, server: FlakyServer): Promise<HTMLElement> {
  vi.stubGlobal("fetch", server.fetch);
  vi.stubGlobal("WebSocket", FakeSocket);
  document.body.innerHTML = '<div id="menu"></div><main id="screen"><h1>화면</h1></main>';
  const main = document.getElementById("screen") as HTMLElement;
  await mount(main);
  await settle();
  return main;
}

const SCREENS: [string, Mount, Record<string, unknown>][] = [
  ["계좌", mountAccount, { "/api/team": team("operating"), "/api/account": account() }],
  ["템플릿", mountTemplates, { "/api/templates/current": replyWith(swingEntry(1, "simulating")) }],
  ["규칙", mountRules, {}],
  ["기록", mountHistory, {}],
];

/** 해요체 문장인가: "~요."로 끝나는 문장이 있고 합쇼체 · 명사 끝맺음("~함")이 없다. */
function haeyo(text: string): boolean {
  return /요[.!]?(\s|$)/.test(text) && !/(습니다|습니까|십시오|못함)/.test(text);
}

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

describe("불러오기 실패 안내", () => {
  for (const [name, mount, reads] of SCREENS) {
    it(`${name}: 상황 · 이유 · 해결 순서의 해요체 문장과 "다시 시도" 버튼`, async () => {
      const main = await open(mount, new FlakyServer(reads));
      const boxes = [...main.querySelectorAll<HTMLElement>('[data-role="load-failed"]')];
      expect(boxes.length, "공통 실패 안내가 하나 이상").toBeGreaterThan(0);
      for (const box of boxes) {
        const text = box.querySelector('[role="alert"]')?.textContent ?? "";
        expect(haeyo(text), `해요체: ${text}`).toBe(true);
        const what = text.indexOf("불러오지 못했어요");
        const why = text.search(/서버|연결/);
        const fix = text.indexOf("다시 시도");
        expect(what, `상황이 먼저: ${text}`).toBeGreaterThanOrEqual(0);
        expect(why, `이유가 상황 뒤: ${text}`).toBeGreaterThan(what);
        expect(fix, `해결이 이유 뒤: ${text}`).toBeGreaterThan(why);
        const retry = box.querySelector<HTMLButtonElement>('button[data-action="retry"]');
        expect(retry?.textContent?.trim()).toBe("다시 시도");
      }
    });
  }

  for (const [name, mount, reads] of SCREENS.slice(0, 2)) {
    it(`${name}: 다시 시도해 성공하면 실패 안내가 사라진다`, async () => {
      const server = new FlakyServer(reads);
      const main = await open(mount, server);
      expect(main.querySelector('[data-role="load-failed"]')).not.toBeNull();
      server.ok = true;
      main.querySelector<HTMLButtonElement>('[data-role="load-failed"] button[data-action="retry"]')?.click();
      await settle();
      expect(main.querySelector('[data-role="load-failed"]'), "안내가 사라진다").toBeNull();
    });
  }
});
