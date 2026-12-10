// 체험판 표시(작업 2026-12-10-demo-live 1-20 server): 체험판의 홈을 열면 체험판임을 알리는 배지가 하나만 보인다.
// 시세 상태가 체험 시세(`demo`)여도 같은 말을 한 번 더 띄우지 않는다. jsdom에서 홈을 그려 본다.
import { beforeAll, describe, expect, it, vi } from "vitest";
import { API } from "../../web/src/paths";

const pages = import.meta.glob<string>("../../web/index.html", { query: "?raw", import: "default", eager: true });

async function settle(): Promise<void> {
  for (let i = 0; i < 10; i++) await new Promise((resolve) => setTimeout(resolve, 0));
}

let socket: FakeSocket | null = null;

class FakeSocket {
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  onerror: (() => void) | null = null;
  constructor() {
    socket = this;
  }
  close(): void {}
}

beforeAll(async () => {
  const html = Object.values(pages)[0];
  document.body.innerHTML = new DOMParser().parseFromString(html, "text/html").body.innerHTML;
  vi.stubGlobal("WebSocket", FakeSocket);
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: RequestInfo | URL, init?: RequestInit) => {
      const method = (init?.method ?? "GET").toUpperCase();
      if (method === "POST" && String(url) === API.session) return new Response("{}", { status: 200 });
      if (method === "GET" && String(url) === API.setup) {
        return new Response(JSON.stringify({ started: true, demo: true, trial: true, items: [] }), { status: 200 });
      }
      return new Response("{}", { status: 404 });
    }),
  );
  await import("../../web/src/setup/main");
  await settle();
  socket?.onopen?.();
  socket?.onmessage?.({ data: JSON.stringify({ kind: "feed_status", payload: { state: "demo" } }) });
  await settle();
});

/** 홈 위 상태 줄에서 보이는 배지 글들. */
function badges(): string[] {
  const status = document.getElementById("status") as HTMLElement;
  return Array.from(status.querySelectorAll("li"))
    .filter((item) => !item.hidden)
    .map((item) => (item.textContent ?? "").trim());
}

describe("체험판 표시", () => {
  it("체험판의 홈에는 체험판임을 알리는 배지가 하나만 보인다", () => {
    // 검증: 1-20
    const shown = badges().filter((text) => /체험|시연|가짜/.test(text));
    expect(shown).toHaveLength(1);
    expect(shown[0]).toContain("체험판");
  });
});
