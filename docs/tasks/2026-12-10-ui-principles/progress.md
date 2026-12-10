# 화면을 UI/UX 원칙대로 다시 다듬기 진행

> 전체 19개 중 19개 완료. 남은 일이 없어요.

## 남은 일

위에서부터 해요. 먼저 할 일이 생기면 위에 끼우고, 있던 일은 아래로 밀려요.

## 완료

- [x] 1-1 승인 카드 — 사무실 (/office/) · 폰 (/phone/) · 규칙 (/rules/) › 승인을 기다리는 주문이 있으면 › 거절 버튼이 왼쪽, 승인 버튼이 오른쪽에 있어요. (server)
  - 검사: `crates/server/tests/web/ui-choice.test.ts`
- [x] 1-2 승인 카드 — 사무실 (/office/) · 폰 (/phone/) · 규칙 (/rules/) › 승인을 기다리는 주문이 있으면 › 승인 버튼만 강조색으로 채워지고 거절 버튼은 테두리 버튼이에요. (server)
  - 검사: `crates/server/tests/web/ui-choice.test.ts`
- [x] 1-3 승인 카드 — 사무실 (/office/) · 폰 (/phone/) · 규칙 (/rules/) › 폰 폭(402px)에서 승인 카드를 보면 › 거절 · 승인 두 버튼의 폭이 같아요. (server)
  - 검사: `crates/server/tests/e2e/ui-principles.spec.ts`
- [x] 1-4 확인 창 — 계좌 (/account/) · 템플릿 (/templates/) › 전체 정지 · 다시 시작 · 실전 운용 시작 · 실전 운용 멈추기를 누르면 › 브라우저 기본 확인 창(window.confirm)이 뜨지 않고 화면 안 확인 창이 떠요. (server)
  - 검사: `crates/server/tests/web/ui-confirm.test.ts`
- [x] 1-5 확인 창 — 계좌 (/account/) · 템플릿 (/templates/) › 전체 정지 · 다시 시작 · 실전 운용 시작 · 실전 운용 멈추기를 누르면 › 확인 창 버튼은 왼쪽 "닫기", 오른쪽 결과 동사(예: "전체 정지")예요. (server)
  - 검사: `crates/server/tests/web/ui-confirm.test.ts`
- [x] 1-6 확인 창 — 계좌 (/account/) · 템플릿 (/templates/) › 확인 창에서 닫기를 누르면 › 서버에 아무 요청도 보내지 않고 창만 닫혀요. (server)
  - 검사: `crates/server/tests/web/ui-confirm.test.ts`
- [x] 1-7 불러오기 실패 — 모든 관리 화면 › 화면 자료를 불러오지 못하면 › 상황 · 이유 · 해결 순서의 해요체 문장과 "다시 시도" 버튼이 보여요. (server)
  - 검사: `crates/server/tests/web/ui-load-failed.test.ts`
- [x] 1-8 불러오기 실패 — 모든 관리 화면 › 다시 시도를 누르면 › 자료를 다시 불러와 성공하면 실패 안내가 사라져요. (server)
  - 검사: `crates/server/tests/web/ui-load-failed.test.ts`
- [x] 1-9 빈 상태 — 홈 (/) › 받은 시세가 아직 없으면 › 상황 한 문장과 다음에 할 일로 가는 버튼이 보여요. (server)
  - 검사: `crates/server/tests/web/ui-copy.test.ts`
- [x] 1-10 말투 · 낱말 — 모든 화면 › 홈 · 계좌 · 기록 · 규칙 · 템플릿 · 설정 · 키 · 폰 · 사무실을 열면 › 화면 글에 합쇼체("~습니다", "~하세요")가 없어요. (server)
  - 검사: `crates/server/tests/web/ui-copy.test.ts`
- [x] 1-11 말투 · 낱말 — 모든 화면 › 설정에서 AI CLI를 확인하는 버튼을 보면 › 버튼 글이 "확인"이 아니라 하는 일 그대로("확인하고 저장")예요. (server)
  - 검사: `crates/server/tests/web/ui-copy.test.ts`
- [x] 1-12 버튼 · 크기 · 배치 — 모든 화면 › 어느 화면이든 처음 열면 › 강조색으로 채운 버튼이 한 번에 하나 이하예요. (server)
  - 검사: `crates/server/tests/e2e/ui-principles.spec.ts`
- [x] 1-13 버튼 · 크기 · 배치 — 모든 화면 › 폰 폭(402px)에서 버튼 · 탭 · 입력칸을 보면 › 높이가 모두 44px 이상이에요. (server)
  - 검사: `crates/server/tests/e2e/ui-principles.spec.ts`
- [x] 1-14 버튼 · 크기 · 배치 — 모든 화면 › 화면 CSS를 보면 › 폭 기준(미디어 쿼리)은 768px 하나뿐이에요. (server)
  - 검사: `crates/server/tests/web/ui-css-rules.test.ts`
- [x] 1-15 버튼 · 크기 · 배치 — 모든 화면 › 화면 CSS를 보면 › 색은 토큰으로만 쓰고 hex 값은 토큰 파일과 3D 사무실 층에만 있어요. (server)
  - 검사: `crates/server/tests/web/ui-css-rules.test.ts`
- [x] 1-16 버튼 · 크기 · 배치 — 모든 화면 › 카드를 보면 › 한쪽에만 굵은 색 선을 넣은 카드가 없어요. (server)
  - 검사: `crates/server/tests/web/ui-css-rules.test.ts`
- [x] 1-17 버튼 · 크기 · 배치 — 모든 화면 › 카드를 보면 › 카드 안에 테두리 상자를 또 넣은 곳이 없어요. (server)
  - 검사: `crates/server/tests/e2e/ui-principles.spec.ts`
- [x] 1-18 버튼 · 크기 · 배치 — 모든 화면 › 본문 글을 보면 › 글자 크기는 16px이고 줄 사이는 정수 px이에요. (server)
  - 검사: `crates/server/tests/e2e/ui-principles.spec.ts`
- [x] 1-19 버튼 · 크기 · 배치 — 모든 화면 › 본문 글을 보면 › 낱말 중간에서 줄이 나뉘지 않아요. (server)
  - 검사: `crates/server/tests/e2e/ui-principles.spec.ts`

## 확인요청에 남길 것

## 약속과 결정
