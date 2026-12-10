// 화면 빌드(결정 1 · server 11차 · 26차): 설정(`/`) · 키(`/keys`) · 사무실(`/office/`) · 폰(`/phone/`)과
// 관리 화면 넷(`/account/` · `/templates/` · `/rules/` · `/history/`)의 다중 페이지.
// 경로는 이 폴더 기준이다(npm 스크립트는 이 폴더에서 돈다). 빌드 결과 `dist/`는 커밋하고 server가 실행 파일에 넣는다.
// 같은 소스에서 늘 같은 결과(이름의 해시는 내용 해시)가 나와야 한다(verify.sh 3w가 다시 빌드해 대조한다).
import { defineConfig, type Plugin } from "vitest/config";

/** 진짜 린트를 돌리는 시험(결정 41) — 다른 화면 시험과 겹치지 않게 따로 돈다(아래 test.projects). */
const LINT_TEST = "../tests/web/lint-tools.test.ts";

/** three(MIT)의 라이선스 글을 묶음과 함께 dist에 둔다(server 11차 2번). npm 판의 LICENSE 그대로. */
function threeLicense(): Plugin {
  let root = ".";
  return {
    name: "three-license",
    apply: "build",
    configResolved(config) {
      root = config.root;
    },
    async generateBundle() {
      const source = await this.fs.readFile(`${root}/node_modules/three/LICENSE`, { encoding: "utf8" });
      this.emitFile({ type: "asset", fileName: "office/three-LICENSE.txt", source });
    },
  };
}

export default defineConfig({
  base: "/",
  plugins: [threeLicense()],
  // 해시 없이 그대로 나갈 파일(폰의 sw.js · manifest · 아이콘, 사무실 지도 등)은 public/ 아래 같은 경로에 둔다.
  publicDir: "public",
  build: {
    outDir: "dist",
    emptyOutDir: true,
    // 옛 시험이 dist 안에서 같은 뜻의 글을 찾는다(server.md 11차 5번) — 줄이지 않는다.
    minify: false,
    // 모든 대상 브라우저가 modulepreload를 안다. 덧붙는 fetch 코드를 넣지 않는다.
    modulePreload: { polyfill: false },
    rollupOptions: {
      input: {
        setup: "index.html",
        keys: "keys.html",
        office: "office/index.html",
        phone: "phone/index.html",
        // 관리 화면 넷(server 26차 4번): 3D 없이 메뉴 · 공통 부품만 싣는다.
        account: "account/index.html",
        templates: "templates/index.html",
        rules: "rules/index.html",
        history: "history/index.html",
      },
      output: {
        // 이름의 해시는 내용 해시. `-`가 해시 안에 끼지 않게 글자를 좁힌다(`/assets/<이름>-<해시>.js`).
        hashCharacters: "base36",
      },
    },
  },
  // 화면 시험이 이 폴더 밖(../tests/web)에 있다.
  server: { fs: { allow: [".."] } },
  test: {
    environment: "jsdom",
    // (32차) 시험이 사무실 CSS를 `?raw`로 읽는다(내 이름표 색). vitest는 CSS 처리를 끄면 `?raw`도 빈 글로 바꾸므로
    // 사무실 CSS만 처리해 글이 그대로 오게 한다(다른 CSS는 지금처럼 끈다).
    css: { include: [/\/office\/office\.css(\?|$)/] },
    // (결정 41) 린트 시험은 진짜 린트를 돌리려고 시험용 파일을 web/src · tests/web 에 잠깐 쓴다. 화면 소스 전부를 읽는
    // 시험과 겹치면 사라진 파일을 읽어 실패하므로, 린트 시험만 다른 시험이 모두 끝난 뒤 따로 돈다(groupOrder).
    projects: [
      {
        extends: true,
        // 화면 시험은 잠금이 덮는 crates/server/tests/web/ 에 둔다.
        test: {
          name: "screen",
          include: ["../tests/web/**/*.test.ts"],
          exclude: ["**/node_modules/**", LINT_TEST],
          sequence: { groupOrder: 0 },
        },
      },
      { extends: true, test: { name: "lint", include: [LINT_TEST], sequence: { groupOrder: 1 } } },
    ],
  },
});
