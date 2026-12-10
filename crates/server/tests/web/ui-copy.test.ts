// 화면 글(작업 2026-12-10-ui-principles 1-9 · 1-10 · 1-11):
// - 홈(/)의 받은 시세가 없을 때 안내(`#empty`)는 상황 한 문장(해요체)과 다음에 할 일로 가는 버튼이다.
// - 모든 화면 글에 합쇼체("~습니다" · "~습니까" · "~십시오" · "~하세요")가 없다(소스의 글자 · HTML, 주석은 뺀다).
// - 설정의 AI CLI 확인 버튼 글은 "확인"이 아니라 하는 일 그대로 "확인하고 저장"이다.
import { describe, expect, it } from "vitest";
import { readText } from "./source-graph";

const TS = import.meta.glob<string>("../../web/src/**/*.ts", { query: "?raw", import: "default", eager: true });
const PAGES = ["../../web/index.html", "../../web/keys.html", ...Object.keys(import.meta.glob("../../web/*/index.html"))];

/** 주석을 뺀 글(블록 주석 · HTML 주석 · 줄 주석). 문자열 안의 "://"는 주석으로 보지 않는다. */
function code(text: string): string {
  return text
    .replace(/\/\*[\s\S]*?\*\//g, "")
    .replace(/<!--[\s\S]*?-->/g, "")
    .split("\n")
    .map((line) => line.replace(/(^|[^:"'`])\/\/.*$/, "$1"))
    .join("\n");
}

const FORMAL = /[가-힣]*(습니다|습니까|십시오|하세요)/g;

function page(path: string): Document {
  return new DOMParser().parseFromString(readText(path), "text/html");
}

describe("화면 글", () => {
  it("화면 소스와 HTML에 합쇼체가 없다", () => {
    const found: string[] = [];
    const sources: [string, string][] = [...Object.entries(TS), ...PAGES.filter((p) => !/\/(dist|node_modules|public)\//.test(p)).map((p): [string, string] => [p, readText(p)])];
    expect(sources.length).toBeGreaterThan(50);
    for (const [file, text] of sources) {
      for (const m of code(text).matchAll(FORMAL)) found.push(`${file.replace("../../web/", "")}: ${m[0]}`);
    }
    expect(found).toEqual([]);
  });

  it("설정의 AI CLI 확인 버튼 글은 '확인하고 저장'이다", () => {
    const button = page("../../web/index.html").getElementById("b-ai-cli");
    expect(button?.textContent?.trim()).toBe("확인하고 저장");
  });

  it("홈의 시세 없음 안내는 해요체 한 문장과 다음에 할 일로 가는 버튼이다", () => {
    const empty = page("../../web/index.html").getElementById("empty");
    expect(empty, "#empty").not.toBeNull();
    const sentence = empty?.querySelector("p")?.textContent?.trim() ?? "";
    expect(sentence, "해요체 문장").toMatch(/요\.$/);
    const next = empty?.querySelector<HTMLElement>("button, a[href]");
    expect(next, "다음 할 일 버튼").not.toBeNull();
    expect(next?.textContent?.trim().length ?? 0).toBeGreaterThan(1);
    expect(next?.dataset.action ?? next?.getAttribute("href"), "버튼이 하는 일").toBeTruthy();
  });
});
