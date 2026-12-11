// 템플릿 화면은 서버가 정한 판정(값을 보낼 수 있는 칸 · 실전 운용 시작 · 멈추기)을 그대로 쓴다 — 화면에서 다시 세지 않는다
// (작업 2026-12-11-templates-types 1-9 ~ 1-12). 시험 응답은 일부러 서버 값과 옛 화면 판정이 어긋나게 둔다.
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("../../web/src/ui/dialog", () => ({ confirmAction: vi.fn(async () => true) }));
import type { TemplateEntry, TemplatesReply } from "../../web/src/templates/model";
import { fieldRows } from "../../web/src/templates/model";
import { mountTemplates } from "../../web/src/templates/screen";
import { renderFields } from "../../web/src/templates/view";
import { replyWith, swingEntry } from "./template-fixture";

/** 서버 판정을 옛 화면 판정과 어긋나게 바꾼 템플릿. */
function flipped(entry: TemplateEntry, change: Partial<TemplateEntry>): TemplateEntry {
  return {
    ...entry,
    ...change,
    fields: entry.fields.map((field) => ({ ...field, adjustable: field.key === "max_positions" })),
  };
}

async function settle(): Promise<void> {
  for (let i = 0; i < 20; i++) await new Promise((resolve) => setTimeout(resolve, 0));
}

/** 읽기 응답만 주는 가짜 서버로 화면을 띄운다. */
async function open(view: TemplatesReply): Promise<HTMLElement> {
  const json = (status: number, value: unknown) =>
    new Response(JSON.stringify(value), { status, headers: { "Content-Type": "application/json" } });
  vi.stubGlobal(
    "fetch",
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = (init?.method ?? "GET").toUpperCase();
      if (method === "POST" && url === "/api/session") return json(200, {});
      if (method === "GET" && url === "/api/templates/current") return json(200, view);
      return json(404, { error: "not_found" });
    }),
  );
  document.body.innerHTML = '<div id="menu"></div><main id="screen"><h1>템플릿</h1></main>';
  const main = document.getElementById("screen") as HTMLElement;
  await mountTemplates(main);
  await settle();
  return main;
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("템플릿 화면 · 서버가 보낸 판정", () => {
  it("서버가 값을 보낼 수 있다고 한 칸만 위험 한도 묶음에 입력 칸으로 보인다", () => {
    // 검증: 1-9
    const table = renderFields(fieldRows(flipped(swingEntry(1, "simulating"), {})));
    const risk = table.querySelector('[data-group="risk"]');
    expect(risk?.querySelector('tr[data-key="max_positions"]')).not.toBeNull();
    expect(risk?.querySelector('tr[data-key="risk_per_trade_pct"]')).toBeNull();
    const input = risk?.querySelector<HTMLInputElement>('tr[data-key="max_positions"] input');
    expect(input?.readOnly).toBe(false);
  });

  it("서버가 보기만 한다고 한 칸은 운용 방식 묶음에 보기만으로 보인다", () => {
    // 검증: 1-10
    const table = renderFields(fieldRows(flipped(swingEntry(1, "simulating"), {})));
    const other = table.querySelector('[data-group="other"]');
    const input = other?.querySelector<HTMLInputElement>('tr[data-key="risk_per_trade_pct"] input');
    expect(input).not.toBeUndefined();
    expect(input?.readOnly).toBe(true);
    expect(input?.placeholder).toBe("보기만");
  });

  it("서버가 실전 운용을 시작할 수 있다고 하면 실전 운용 시작을 누를 수 있다", async () => {
    // 검증: 1-11
    const main = await open(replyWith(flipped(swingEntry(1, "simulating"), { can_promote: true })));
    const promote = main.querySelector<HTMLButtonElement>('button[data-action="promote"]');
    expect(promote?.disabled).toBe(false);
    const held = await open(replyWith(flipped(swingEntry(1, "promotion_pending"), { can_promote: false })));
    expect(held.querySelector<HTMLButtonElement>('button[data-action="promote"]')?.disabled).toBe(true);
  });

  it("서버가 멈출 수 있다고 하면 멈추기 단추가 보인다", async () => {
    // 검증: 1-12
    const main = await open(replyWith(flipped(swingEntry(1, "simulating"), { can_stop: true })));
    expect(main.querySelector('button[data-action="stop"]')).not.toBeNull();
    const live = await open(replyWith(flipped(swingEntry(1, "live"), { can_stop: false })));
    expect(live.querySelector('button[data-action="stop"]')).toBeNull();
  });
});
