# 화면 린트를 Oxlint로 바꾸기 진행

> 전체 12개 중 12개 완료. 남은 일이 없어요.

## 남은 일

위에서부터 해요. 먼저 할 일이 생기면 위에 끼우고, 있던 일은 아래로 밀려요.

## 완료

- [x] 1-1 화면 개발 의존성 (crates/server/web/package.json) › 개발 의존성을 보면 › Oxlint · oxlint-tsgolint가 있고 ESLint 쪽 셋은 없어서 모두 일곱이에요. (server)
  - 검사: `crates/server/tests/web/lint-tools.test.ts`
- [x] 1-2 화면 개발 의존성 (crates/server/web/package.json) › 판을 보면 › 일곱 모두 정한 판(oxlint 1.95.0 · vite 8.4.0 등)으로 정확히 적혀 있어요. (server)
  - 검사: `crates/server/tests/web/lint-tools.test.ts`
- [x] 1-3 화면 린트 실행 › `npm run lint`를 부르면 › `web/lint.mjs`가 Oxlint를 형 정보 · 경고 0으로 돌려요. (server)
  - 검사: `crates/server/tests/web/lint-tools.test.ts`
- [x] 1-4 화면 린트 실행 › 파일 없이 부르면 › `web/src` · `tests/web` · `tests/e2e` 전부를 봐요. (server)
  - 검사: `crates/server/tests/web/lint-tools.test.ts`
- [x] 1-5 화면 린트 실행 › 뒤에 파일을 붙여 부르면 › crates/server 기준 경로로 준 그 파일만 봐요. (server)
  - 검사: `crates/server/tests/web/lint-tools.test.ts`
- [x] 1-6 화면 린트 실행 › 린트 설정을 찾으면 › `web/eslint.config.js`는 없고 `web/.oxlintrc.json` 하나예요. (server)
  - 검사: `crates/server/tests/web/lint-tools.test.ts`
- [x] 1-7 린트 규칙 (web/.oxlintrc.json) › 실행 코드에서 HTML 글을 넣는 속성을 쓰면 › `innerHTML` · `outerHTML` · `document.write` 등 다섯을 막아요. (server)
  - 검사: `crates/server/tests/web/lint-tools.test.ts`
- [x] 1-8 린트 규칙 (web/.oxlintrc.json) › 실행 코드에서 브라우저 저장소를 쓰면 › 쿠키 · `localStorage` 등 넷을 속성과 전역 이름 둘 다로 막아요. (server)
  - 검사: `crates/server/tests/web/lint-tools.test.ts`
- [x] 1-9 린트 규칙 (web/.oxlintrc.json) › 실행 코드에서 글로 코드를 실행하면 › `eval` · `new Function` · 글로 주는 `setTimeout`을 막아요. (server)
  - 검사: `crates/server/tests/web/lint-tools.test.ts`
- [x] 1-10 린트 규칙 (web/.oxlintrc.json) › 실행 코드와 시험에서 Promise를 다루면 › 기다리지 않은 Promise · 잘못 넘긴 Promise를 막아요. (server)
  - 검사: `crates/server/tests/web/lint-tools.test.ts`
- [x] 1-11 린트 규칙 (web/.oxlintrc.json) › 실행 코드와 시험에서 같음을 비교하면 › `==`를 막아요. (server)
  - 검사: `crates/server/tests/web/lint-tools.test.ts`
- [x] 1-12 린트 규칙 (web/.oxlintrc.json) › 실행 코드에서 `any`를 쓰면 › 막아요. 별칭 `Obj` · `Data`가 있는 `web/src/loose.ts`만 허락해요. (server)
  - 검사: `crates/server/tests/web/lint-tools.test.ts`

## 확인요청에 남길 것

## 약속과 결정
