# 화면 린트를 Oxlint로 바꾸기

> 화면 코드 린트가 Rust로 만든 Oxlint로 돌아 빨라지고, 린트용 TypeScript 6을 따로 두지 않게 돼요.

## 요구사항

- 화면 린트는 ESLint 대신 Oxlint(형 정보는 tsgolint)로 돌아야 해요.
- ESLint가 막던 것은 Oxlint에서도 그대로 막아야 해요.
- 화면 개발 도구는 나온 지 14일 넘은 가장 새 판으로 올려야 해요.

## 작업내용

### server

#### 화면 개발 의존성 (crates/server/web/package.json)

- 개발 의존성을 보면
  - Oxlint · oxlint-tsgolint가 있고 ESLint 쪽 셋은 없어서 모두 일곱이에요.
- 판을 보면
  - 일곱 모두 정한 판(oxlint 1.95.0 · vite 8.4.0 등)으로 정확히 적혀 있어요.

#### 화면 린트 실행

- `npm run lint`를 부르면
  - `web/lint.mjs`가 Oxlint를 형 정보 · 경고 0으로 돌려요.
- 파일 없이 부르면
  - `web/src` · `tests/web` · `tests/e2e` 전부를 봐요.
- 뒤에 파일을 붙여 부르면
  - crates/server 기준 경로로 준 그 파일만 봐요.
- 린트 설정을 찾으면
  - `web/eslint.config.js`는 없고 `web/.oxlintrc.json` 하나예요.

#### 린트 규칙 (web/.oxlintrc.json)

- 실행 코드에서 HTML 글을 넣는 속성을 쓰면
  - `innerHTML` · `outerHTML` · `document.write` 등 다섯을 막아요.
- 실행 코드에서 브라우저 저장소를 쓰면
  - 쿠키 · `localStorage` 등 넷을 속성과 전역 이름 둘 다로 막아요.
- 실행 코드에서 글로 코드를 실행하면
  - `eval` · `new Function` · 글로 주는 `setTimeout`을 막아요.
- 실행 코드와 시험에서 Promise를 다루면
  - 기다리지 않은 Promise · 잘못 넘긴 Promise를 막아요.
- 실행 코드와 시험에서 같음을 비교하면
  - `==`를 막아요.
- 실행 코드에서 `any`를 쓰면
  - 막아요. 별칭 `Obj` · `Data`가 있는 `web/src/loose.ts`만 허락해요.

## 원본 동작 근거

- 원본에 없음 — 개발 도구만 바꾸고 화면 동작은 그대로예요.

## AI가 정한 것

- Oxlint에 문법 모양 고르기(`no-restricted-syntax`)가 없어 `any` 별칭 10개를 `web/src/loose.ts` 하나로 모아요.
- Oxlint에 인라인 설정 막기가 없어 `oxlint-disable` 주석은 검사기 9번(검사를 끈 곳)이 잡아요.
- Oxfmt는 넣지 않아요 — 지금 포매터가 없어 바꿀 대상이 없고, Oxfmt는 아직 베타예요.

## 기술 참고

- ESLint를 Oxlint로 바꿔요 — tsgolint는 TypeScript 7을 읽어 `typescript-6` 별칭이 필요 없어요.
- Oxlint는 `..` 경로를 받지 않아 crates/server에서 돌고, `lint.mjs`가 tsgolint 자리를 알려 줘요.
- 판은 공급망 규칙(나온 지 14일 이상)에 맞춰 골라요.
