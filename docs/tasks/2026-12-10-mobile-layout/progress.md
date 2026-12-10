# 폰에서 모든 화면이 잘리지 않게 진행

> 전체 13개 중 13개 완료. 남은 일이 없어요.

## 남은 일

위에서부터 해요. 먼저 할 일이 생기면 위에 끼우고, 있던 일은 아래로 밀려요.

## 완료

- [x] 1-1 사무실 (/office/) › 폭 402px · 높이 700px에서 가벼운 화면을 열면 › 담당 여섯 칸이 목록 안에서 따로 내리지 않아도 모두 보여요. (server)
  - 검사: `crates/server/tests/e2e/phone-layout-keep.spec.ts`
- [x] 1-5 사무실 (/office/) › 폭 402px에서 3D 화면을 열면 › 3D 그림의 높이가 화면 높이의 40% 이상이에요. (server)
  - 검사: `crates/server/tests/e2e/phone-layout-keep.spec.ts`
- [x] 1-7 사무실 (/office/) › 폭 402px에서 3D 화면을 열면 › 페이지가 가로로 넘치지 않아요. (server)
  - 검사: `crates/server/tests/e2e/phone-layout-keep.spec.ts`
- [x] 1-10 사무실 (/office/) › 폭 1280px에서 사무실을 열면 › 지금처럼 대화 칸이 담당 목록의 오른쪽 옆에 있어요. (server)
  - 검사: `crates/server/tests/e2e/phone-layout-keep.spec.ts`
- [x] 1-11 모든 화면 › 폭 402px에서 설정 · 사무실 · 계좌 · 템플릿 · 규칙 · 히스토리 화면을 열면 › 어느 화면도 가로로 넘치지 않아요. (server)
  - 검사: `crates/server/tests/e2e/phone-layout-keep.spec.ts`
- [x] 1-2 사무실 (/office/) › 폭 402px · 높이 700px에서 가벼운 화면을 열면 › 대화가 쌓이는 칸의 높이가 화면 높이의 절반 이상이에요. (server)
  - 검사: `crates/server/tests/e2e/phone-layout.spec.ts`
- [x] 1-3 사무실 (/office/) › 폭 402px · 높이 700px에서 가벼운 화면을 열면 › 입력칸과 보내기 단추가 화면 안에 보여요. (server)
  - 검사: `crates/server/tests/e2e/phone-layout.spec.ts`
- [x] 1-4 사무실 (/office/) › 폭 402px에서 페이지를 맨 아래까지 내리면 › 입력칸과 보내기 단추가 화면 안에 보여요. (server)
  - 검사: `crates/server/tests/e2e/phone-layout.spec.ts`
- [x] 1-6 사무실 (/office/) › 폭 402px에서 3D 화면을 열면 › 대화가 쌓이는 칸의 높이가 화면 높이의 절반 이상이에요. (server)
  - 검사: `crates/server/tests/e2e/phone-layout.spec.ts`
- [x] 1-8 사무실 (/office/) › 폭 402px에서 사무실을 열면 › 어제 메모는 제목만 보이고 내용은 접혀 있어요. (server)
  - 검사: `crates/server/tests/e2e/phone-layout.spec.ts`
- [x] 1-9 사무실 (/office/) › 폭 402px에서 어제 메모 제목을 누르면 › 메모 내용이 펼쳐져요. (server)
  - 검사: `crates/server/tests/e2e/phone-layout.spec.ts`
- [x] 1-12 모든 화면 › 폭 402px에서 설정 화면을 열면 › 입력칸과 등록 단추가 화면 폭 안에 들어가요. (server)
  - 검사: `crates/server/tests/e2e/phone-layout.spec.ts`
- [x] 1-13 홈 (/) › 폭 402px에서 홈을 열면 › 시세 표를 옆으로 밀지 않아도 종목 · 현재가 · 거래량이 다 보여요. (server)
  - 검사: `crates/server/tests/e2e/phone-layout.spec.ts`

## 확인요청에 남길 것

- 시험 잠금을 풀고 고침: crates/server/tests/e2e/phone-layout.spec.ts (1-12, 1-13, 1-2, 1-3, 1-4, 1-6, 1-8, 1-9) — 입력칸 시험 1-3 · 1-4 가 팀 방에서 숨는 #chat-input 을 재서 늘 실패 — 보이는 입력칸(#chat-form .mention-input)을 재게 고침

## 약속과 결정
