// 폰 화면 서버 값(작업 2026-12-11-phone-types, 1-5 ~ 1-7): 승인 카드 보강 줄은 서버가 보낸 글(`votes_text` ·
// `clamps[].text`)을 그대로 그리고, 글이 없으면 숨는다. 폰 승인 카드의 확인 칸은 서버의 `short_code`로 채운다.
import { afterEach, describe, expect, it, vi } from "vitest";
import { approvalPath } from "../../web/src/paths";
import { renderApprovalExtras } from "../../web/src/ui/approval-extras";

const pages = import.meta.glob<string>("../../web/phone/index.html", { query: "?raw", import: "default", eager: true });
const ID = "3f9a0c1e5b7d2468ace0f1b3d5c7e9a1";
const FULL = "a1b2c3" + "d".repeat(58);
/** 지문 앞 6자와 일부러 다르게 둔 서버 짧은 코드(화면이 잘라 쓰지 않는지 보려고). */
const SHORT = "778899";

let worker: EventTarget;
let added: Array<[string, EventListenerOrEventListenerObject]> = [];

function json(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });
}

async function fakeFetch(input: RequestInfo | URL, init?: RequestInit): Promise<Response> {
  const url = String(input);
  const method = (init?.method ?? "GET").toUpperCase();
  if (method === "GET" && url === approvalPath(ID)) {
    return json(200, { number: ID, summary: "000660 · 금액 한도", fingerprint: FULL, short_code: SHORT, status: "pending" });
  }
  return json(404, {});
}

async function settle(): Promise<void> {
  for (let i = 0; i < 10; i++) await new Promise((resolve) => setTimeout(resolve, 0));
}

async function mount(): Promise<void> {
  added = [];
  worker = Object.assign(new EventTarget(), { register: vi.fn(async () => ({ pushManager: {} })) });
  const html = Object.values(pages)[0];
  const parsed = new DOMParser().parseFromString(html, "text/html");
  document.body.replaceChildren(...[...parsed.body.childNodes].map((node) => document.importNode(node, true)));
  Object.defineProperty(navigator, "serviceWorker", { configurable: true, value: worker });
  vi.stubGlobal("Notification", { requestPermission: vi.fn(async () => "granted") });
  vi.stubGlobal("fetch", vi.fn(fakeFetch));
  const original = document.addEventListener.bind(document);
  vi.spyOn(document, "addEventListener").mockImplementation((type, listener, options) => {
    if (listener) added.push([type, listener]);
    original(type, listener, options);
  });
  vi.resetModules();
  await import("../../web/src/phone/main");
  vi.mocked(document.addEventListener).mockRestore();
}

afterEach(() => {
  for (const [type, listener] of added) document.removeEventListener(type, listener);
  vi.unstubAllGlobals();
});

function box(): HTMLElement {
  const node = document.createElement("div");
  node.dataset.part = "extras";
  return node;
}

describe("승인 카드 보강 줄은 서버 글을 그린다", () => {
  it("서버가 투표 글 · 한도 글을 보내면 두 줄에 그 글이 그대로 보인다", () => {
    // 검증: 1-5
    const place = box();
    renderApprovalExtras(place, {
      votes: { bull: 1, bear: 1, neutral: 1, abstain: 1 },
      votes_text: "강세 7 · 약세 0 · 중립 0 · 기권 0",
      clamps: [{ limit: "symbol_weight", before: "12", after: "9", reason: "종목 비중 한도", text: "서버가 정한 한도 글" }],
    });
    expect(place.hidden).toBe(false);
    const votes = place.querySelector('[data-part="votes"]')?.textContent ?? "";
    expect(votes).toContain("강세 7 · 약세 0 · 중립 0 · 기권 0");
    expect(votes).not.toContain("강세 1");
    const clamps = [...place.querySelectorAll('[data-part="clamp"]')].map((n) => n.textContent ?? "");
    expect(clamps).toHaveLength(1);
    expect(clamps[0]).toContain("서버가 정한 한도 글");
    expect(clamps[0]).not.toContain("12주 → 9주");
  });

  it("서버가 두 글을 보내지 않으면 보강 자리가 숨는다", () => {
    // 검증: 1-6
    const place = box();
    renderApprovalExtras(place, {
      votes: { bull: 4, bear: 0, neutral: 1, abstain: 1 },
      clamps: [{ limit: "symbol_weight", before: "12", after: "9", reason: "종목 비중 한도" }],
    });
    expect(place.hidden).toBe(true);
    expect(place.childElementCount).toBe(0);
  });
});

describe("폰 승인 카드 확인 칸", () => {
  it("카드를 열면 확인 칸에 서버가 준 짧은 코드가 채워진다", async () => {
    // 검증: 1-7
    await mount();
    worker.dispatchEvent(new MessageEvent("message", { data: { type: "open", link: `http://localhost/phone/approvals/${ID}` } }));
    await settle();
    const card = document.querySelector('[data-card="approval"]') as HTMLElement;
    expect(card.hidden).toBe(false);
    expect((card.querySelector('[data-field="code"]') as HTMLInputElement).value).toBe(SHORT);
  });
});
