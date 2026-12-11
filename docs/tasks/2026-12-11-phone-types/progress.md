# 폰 화면 응답 형과 승인 보강 글을 서버로 진행

> 전체 7개 중 7개 완료. 남은 일이 없어요.

## 남은 일

위에서부터 해요. 먼저 할 일이 생기면 위에 끼우고, 있던 일은 아래로 밀려요.

## 완료

- [x] 1-1 승인 카드 (GET /api/approvals/{id} · 사무실 승인 알림) › 요청에 투표 수가 있으면 › "강세 n · 약세 n · 중립 n · 기권 n" 투표 글이 실려요. (server)
  - 검사: `crates/server/tests/round90.rs`
- [x] 1-2 승인 카드 (GET /api/approvals/{id} · 사무실 승인 알림) › 요청에 한도 적용 기록이 있으면 › 한도 줄마다 "12주 → 9주(종목 비중 한도)" 같은 글이 실려요. (server)
  - 검사: `crates/server/tests/round90.rs`
- [x] 1-3 승인 카드 (GET /api/approvals/{id} · 사무실 승인 알림) › 투표 수 · 한도 기록이 없는 요청이면 › 투표 글 · 한도 글 칸이 실리지 않아요. (server)
  - 검사: `crates/server/tests/round90.rs`
- [x] 1-4 화면 형 파일 (web/src/api/types.gen.ts) › 서버 폰 응답 형과 커밋된 화면 형 파일이 다르면 › 시험이 실패하고 다시 만드는 명령을 알려 줘요. (server)
  - 검사: `crates/server/tests/round90.rs`
- [x] 1-5 승인 카드 보강 줄 (/phone/ · 사무실 승인 카드) › 서버가 투표 글 · 한도 글을 보내면 › 투표 줄 · 한도 줄에 서버 글이 그대로 보여요. (server)
  - 검사: `crates/server/tests/web/phone-server-values.test.ts`
- [x] 1-6 승인 카드 보강 줄 (/phone/ · 사무실 승인 카드) › 서버가 두 글을 보내지 않으면 › 보강 자리가 숨겨져요. (server)
  - 검사: `crates/server/tests/web/phone-server-values.test.ts`
- [x] 1-7 폰 승인 카드 (/phone/) › 승인 카드를 열면 › 확인 칸에 서버가 준 짧은 코드(지문 앞 6자)가 미리 채워져요. (server)
  - 검사: `crates/server/tests/web/phone-server-values.test.ts`

## 확인요청에 남길 것

## 약속과 결정
