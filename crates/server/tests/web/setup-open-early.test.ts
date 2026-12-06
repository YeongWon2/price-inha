// 설정 열기 클릭이 사라지지 않게(2026-12-07 작업 setup-open-race 1번 server): 서버의 첫 설정 상태가 오기 전에
// "설정 열기"를 누르면, 상태(시작됨)가 온 뒤에도 설정 화면이 열려 있다. jsdom에서 단추를 눌러 본다.
import { beforeAll, describe, expect, it, vi } from "vitest";
import { API } from "../../web/src/paths";

const pages = import.meta.glob<string>("../../web/index.html", { query: "?raw", import: "default", eager: true });

async function settle(): Promise<void> {
  for (let i = 0; i < 10; i++) await new Promise((resolve) => setTimeout(resolve, 0));
}

class QuietSocket {
  onopen: (() => void) | null = null;
  onmessage: (() => void) | null = null;
  onclose: (() => void) | null = null;
  onerror: (() => void) | null = null;
  close(): void {}
}

// 첫 설정 상태 응답을 붙잡아 두었다가 시험이 놓는다.
let releaseStatus: () => void = () => {};
const statusHeld = new Promise<void>((resolve) => {
  releaseStatus = resolve;
});

const view = (id: string) => document.getElementById(id) as HTMLElement;

beforeAll(async () => {
  const html = Object.values(pages)[0];
  document.body.innerHTML = new DOMParser().parseFromString(html, "text/html").body.innerHTML;
  vi.stubGlobal("WebSocket", QuietSocket);
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: RequestInfo | URL, init?: RequestInit) => {
      const method = (init?.method ?? "GET").toUpperCase();
      if (method === "POST" && String(url) === API.session) return new Response("{}", { status: 200 });
      if (method === "GET" && String(url) === API.setup) {
        await statusHeld;
        return new Response(JSON.stringify({ started: true, demo: true, items: [] }), { status: 200 });
      }
      return new Response("{}", { status: 404 });
    }),
  );
  await import("../../web/src/setup/main");
  await settle();
});

describe("설정 열기", () => {
  it("첫 상태가 오기 전에 누른 설정 열기는 상태(시작됨)가 온 뒤에도 설정 화면을 연 채로 둔다", async () => {
    // 검증: 1-1
    (document.getElementById("open-setup") as HTMLButtonElement).click();
    releaseStatus();
    await settle();
    expect(view("setup-view").hidden).toBe(false);
    expect(view("main-view").hidden).toBe(true);
  });
});
