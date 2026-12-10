// 화면 CSS 규칙(작업 2026-12-10-ui-principles 1-14 · 1-15 · 1-16):
// - 폭 기준(미디어 쿼리)은 768px 하나뿐이다: `(max-width: 767px)` · `(min-width: 768px)`만 쓴다.
// - 색 hex 값은 토큰 파일(ui/tokens.css)과 3D 사무실 층(이름표 · 말풍선 · 자막 · 머리 위 표시 · 범례)에만 있다.
//   사무실의 채팅 칸 · 위 줄 · 카드는 예외가 아니다.
// - 한쪽에만 굵은(2px 이상) 색 선을 넣은 규칙이 없다(두 변을 같이 그리는 화살표 모양은 한쪽 선이 아니다).
import { describe, expect, it } from "vitest";
import { CSS_SOURCES as CSS } from "./source-graph";

const TOKENS_FILE = "../../web/src/ui/tokens.css";
const OFFICE_FILE = "../../web/src/office/office.css";
/** 3D 사무실 층(원본 DeskRPG 색을 그대로 쓰는 곳)의 선택자 머리. */
const OFFICE_3D = /^(\.tag\b|\.room-tag|#controls-hint|\.talk-hint|\.bubble|\.speech-rail|\.caption|\.mark-|\.legend\b|#light-list li > \.mark-|\d+%)/;

const strip = (css: string) => css.replace(/\/\*[\s\S]*?\*\//g, "");

/** (선택자, 몸통) 목록. @media · @keyframes 안쪽 규칙도 평평하게 꺼낸다. */
function rules(css: string): [string, string][] {
  return [...strip(css).matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => [m[1].trim().replace(/^@[^{]*\{\s*/, ""), m[2]]);
}

describe("화면 CSS 규칙", () => {
  it("CSS 파일을 읽는다", () => {
    expect(Object.keys(CSS).length).toBeGreaterThan(10);
  });

  it("폭 기준(미디어 쿼리)은 768px 하나뿐이다", () => {
    const bad: string[] = [];
    for (const [file, css] of Object.entries(CSS)) {
      for (const m of strip(css).matchAll(/@media([^{]*)\{/g)) {
        for (const w of m[1].matchAll(/\((max|min)-width\s*:\s*([^)]+)\)/g)) {
          const ok = (w[1] === "max" && w[2].trim() === "767px") || (w[1] === "min" && w[2].trim() === "768px");
          if (!ok) bad.push(`${file}: @media${m[1].trim()}`);
        }
      }
    }
    expect(bad).toEqual([]);
  });

  it("hex 색은 토큰 파일과 3D 사무실 층에만 있다", () => {
    const bad: string[] = [];
    for (const [file, css] of Object.entries(CSS)) {
      if (file === TOKENS_FILE) continue;
      for (const [selector, body] of rules(css)) {
        if (!/#[0-9a-fA-F]{3,8}\b/.test(body)) continue;
        if (file === OFFICE_FILE && selector.split(",").every((s) => OFFICE_3D.test(s.trim()))) continue;
        bad.push(`${file}: ${selector}`);
      }
    }
    expect(bad).toEqual([]);
  });

  it("한쪽에만 굵은 색 선을 넣은 규칙이 없다", () => {
    const bad: string[] = [];
    for (const [file, css] of Object.entries(CSS)) {
      for (const [selector, body] of rules(css)) {
        const thick = new Set<string>();
        for (const m of body.matchAll(/border-(left|right|top|bottom|inline-start|inline-end)(?:-width)?\s*:\s*(\d+(?:\.\d+)?)px/g)) {
          if (Number(m[2]) >= 2) thick.add(m[1]);
        }
        // 왼쪽 · 오른쪽 한 변만 굵으면 카드 옆줄이다(위 · 아래 한 변은 탭 밑줄 같은 것이라 따지지 않는다).
        const side = [...thick].every((s) => /left|right|inline/.test(s));
        if (thick.size === 1 && side) bad.push(`${file}: ${selector}`);
      }
    }
    expect(bad).toEqual([]);
  });
});
