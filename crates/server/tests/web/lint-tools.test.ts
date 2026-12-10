// 화면 린트를 Oxlint로(2026-12-10-oxlint 1-1 ~ 1-12): 개발 의존성 · 판, `npm run lint`(web/lint.mjs)의 범위,
// web/.oxlintrc.json 규칙이 정말 막는지. 규칙은 진짜 린트를 시험용 파일(probe)에 돌려 본다 — 쓰고 곧 지운다.
// (이 저장소의 화면 의존성에는 Node 형 정의가 없어 내장 모듈을 이름으로 받는다.)
import { afterEach, describe, expect, it } from "vitest";
import { readText } from "./source-graph";

interface Fs {
  existsSync(path: string): boolean;
  writeFileSync(path: string, text: string): void;
  rmSync(path: string, options: { force: boolean }): void;
}
interface Spawned {
  status: number | null;
  stdout: string;
  stderr: string;
}
interface ChildProcess {
  spawnSync(cmd: string, args: string[], options: { cwd: string; encoding: "utf8" }): Spawned;
}
const host = globalThis as unknown as { process: { execPath: string; getBuiltinModule(name: string): unknown } };
const fs = host.process.getBuiltinModule("node:fs") as Fs;
const cp = host.process.getBuiltinModule("node:child_process") as ChildProcess;
const url = host.process.getBuiltinModule("node:url") as { fileURLToPath(u: string): string };
const path = host.process.getBuiltinModule("node:path") as { join(...parts: string[]): string; dirname(p: string): string };

// 글 경로로 쓴다(vite 가 `new URL(상대, import.meta.url)`을 자산 주소로 바꾸고, jsdom 의 URL 은 Node 가 받지 않는다).
const CRATE = path.join(path.dirname(url.fileURLToPath(import.meta.url)), "..", "..");
const WEB = path.join(CRATE, "web");
const SRC_PROBE = "web/src/zz-lint-probe.ts";
const TEST_PROBE = "tests/web/zz-lint-probe.ts";
const LONG = 180_000;

interface Pkg {
  scripts?: Record<string, string>;
  dependencies?: Record<string, string>;
  devDependencies?: Record<string, string>;
}
const pkg = (): Pkg => JSON.parse(readText("../../web/package.json")) as Pkg;

const written: string[] = [];
function probe(rel: string, text: string): void {
  fs.writeFileSync(path.join(CRATE, rel), text);
  written.push(rel);
}
afterEach(() => {
  for (const rel of written.splice(0)) fs.rmSync(path.join(CRATE, rel), { force: true });
});

/** `npm run lint`와 같은 실행(web 폴더에서 `node lint.mjs [파일…]`). */
function lint(files: string[] = []): { code: number | null; out: string } {
  const r = cp.spawnSync(host.process.execPath, ["lint.mjs", ...files], { cwd: WEB, encoding: "utf8" });
  return { code: r.status, out: `${r.stdout}${r.stderr}` };
}

/** 출력에서 그 규칙이 걸린 수(`eslint(eqeqeq)` · `typescript(no-explicit-any)` 꼴). */
function hits(out: string, rule: string): number {
  return out.split(`(${rule})`).length - 1;
}

describe("화면 개발 의존성", () => {
  it("1-1 Oxlint · oxlint-tsgolint가 있고 ESLint 쪽 셋은 없어서 모두 일곱이다", () => {
    expect(Object.keys(pkg().devDependencies ?? {}).sort()).toEqual([
      "@playwright/test",
      "jsdom",
      "oxlint",
      "oxlint-tsgolint",
      "typescript",
      "vite",
      "vitest",
    ]);
  });

  it("1-2 일곱 모두 정한 판으로 정확히 적혀 있다", () => {
    expect(pkg().devDependencies).toEqual({
      "@playwright/test": "1.65.1",
      jsdom: "31.0.1",
      oxlint: "1.95.0",
      "oxlint-tsgolint": "7.0.2008",
      typescript: "7.0.2",
      vite: "8.4.0",
      vitest: "5.1.2",
    });
  });
});

describe("화면 린트 실행", () => {
  it("1-3 npm run lint 는 web/lint.mjs 로 Oxlint를 형 정보 · 경고 0으로 돌린다", () => {
    expect(pkg().scripts?.lint).toBe("node lint.mjs");
    const runner = readText("../../web/lint.mjs");
    expect(runner).toContain("oxlint");
    expect(runner).toContain('"--type-aware"');
    expect(runner).toMatch(/"--max-warnings",\s*"0"/);
  });

  it(
    "1-4 파일 없이 부르면 web/src · tests/web · tests/e2e 전부를 본다",
    () => {
      expect(lint().code).toBe(0);
      probe(TEST_PROBE, "export const same = (a: unknown): boolean => a == 1;\n");
      const r = lint();
      expect(r.code).not.toBe(0);
      expect(hits(r.out, "eqeqeq")).toBe(1);
    },
    LONG,
  );

  it(
    "1-5 뒤에 파일을 붙여 부르면 crates/server 기준 경로로 준 그 파일만 본다",
    () => {
      probe(TEST_PROBE, "export const same = (a: unknown): boolean => a == 1;\n");
      probe(SRC_PROBE, "export const ok = 1;\n");
      expect(lint([SRC_PROBE]).code).toBe(0);
      expect(lint([TEST_PROBE]).code).not.toBe(0);
    },
    LONG,
  );

  it("1-6 린트 설정은 web/.oxlintrc.json 하나이고 eslint.config.js 는 없다", () => {
    expect(fs.existsSync(path.join(WEB, "eslint.config.js"))).toBe(false);
    expect(fs.existsSync(path.join(WEB, ".oxlintrc.json"))).toBe(true);
    expect(() => JSON.parse(readText("../../web/.oxlintrc.json")) as unknown).not.toThrow();
  });
});

describe("린트 규칙", () => {
  it(
    "1-7 실행 코드에서 HTML 글을 넣는 속성 다섯을 막는다",
    () => {
      probe(
        SRC_PROBE,
        [
          "export function f(e: HTMLElement): void {",
          '  e.innerHTML = "x";',
          '  e.outerHTML = "x";',
          '  e.insertAdjacentHTML("beforeend", "x");',
          '  document.write("x");',
          '  document.writeln("x");',
          "}",
          "",
        ].join("\n"),
      );
      const r = lint([SRC_PROBE]);
      expect(r.code).not.toBe(0);
      expect(hits(r.out, "no-restricted-properties")).toBe(5);
    },
    LONG,
  );

  it(
    "1-8 실행 코드에서 브라우저 저장소를 속성과 전역 이름 둘 다로 막는다",
    () => {
      probe(
        SRC_PROBE,
        [
          "export function f(): string {",
          "  window.localStorage.clear();",
          "  window.sessionStorage.clear();",
          '  window.indexedDB.open("x");',
          "  localStorage.clear();",
          "  sessionStorage.clear();",
          '  indexedDB.open("x");',
          "  return document.cookie;",
          "}",
          "",
        ].join("\n"),
      );
      const r = lint([SRC_PROBE]);
      expect(r.code).not.toBe(0);
      expect(hits(r.out, "no-restricted-properties")).toBe(4);
      expect(hits(r.out, "no-restricted-globals")).toBe(3);
    },
    LONG,
  );

  it(
    "1-9 실행 코드에서 eval · new Function · 글로 주는 setTimeout 을 막는다",
    () => {
      probe(
        SRC_PROBE,
        [
          "export function f(): unknown {",
          '  setTimeout("go()", 1);',
          '  const g = new Function("return 1");',
          '  return [eval("1"), g];',
          "}",
          "",
        ].join("\n"),
      );
      const r = lint([SRC_PROBE]);
      expect(r.code).not.toBe(0);
      expect(hits(r.out, "no-eval")).toBeGreaterThan(0);
      expect(hits(r.out, "no-new-func")).toBeGreaterThan(0);
      expect(hits(r.out, "no-implied-eval")).toBeGreaterThan(0);
    },
    LONG,
  );

  it(
    "1-10 실행 코드와 시험에서 기다리지 않은 Promise · 잘못 넘긴 Promise 를 막는다",
    () => {
      const bad = [
        "export function f(p: Promise<number>): void {",
        "  p.then(() => 1);",
        "  [1].forEach(async () => {",
        "    await p;",
        "  });",
        "}",
        "",
      ].join("\n");
      probe(SRC_PROBE, bad);
      probe(TEST_PROBE, bad);
      const r = lint([SRC_PROBE, TEST_PROBE]);
      expect(r.code).not.toBe(0);
      expect(hits(r.out, "no-floating-promises")).toBe(2);
      expect(hits(r.out, "no-misused-promises")).toBe(2);
    },
    LONG,
  );

  it(
    "1-11 실행 코드와 시험에서 == 를 막는다",
    () => {
      const bad = "export const same = (a: unknown): boolean => a == 1;\n";
      probe(SRC_PROBE, bad);
      probe(TEST_PROBE, bad);
      const r = lint([SRC_PROBE, TEST_PROBE]);
      expect(r.code).not.toBe(0);
      expect(hits(r.out, "eqeqeq")).toBe(2);
    },
    LONG,
  );

  it(
    "1-12 실행 코드의 any 를 막고, 별칭 Obj · Data 가 있는 web/src/loose.ts 만 허락한다",
    () => {
      const loose = readText("../../web/src/loose.ts");
      expect(loose).toMatch(/export type Obj = any;/);
      expect(loose).toMatch(/export type Data = any;/);
      const sources = import.meta.glob<string>("../../web/src/**/*.ts", {
        query: "?raw",
        import: "default",
        eager: true,
      });
      const others = Object.entries(sources).filter(([k, text]) => !k.endsWith("/loose.ts") && /\bany\b\s*;/.test(text));
      expect(others.map(([k]) => k)).toEqual([]);
      expect(lint(["web/src/loose.ts"]).code).toBe(0);
      probe(SRC_PROBE, "export const v: any = 1;\n");
      const r = lint([SRC_PROBE]);
      expect(r.code).not.toBe(0);
      expect(hits(r.out, "no-explicit-any")).toBe(1);
    },
    LONG,
  );
});
