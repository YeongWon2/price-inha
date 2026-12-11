# 팀 상태 응답의 형과 단추 판정을 서버로 진행

> 전체 6개 중 6개 완료. 남은 일이 없어요.

## 남은 일

위에서부터 해요. 먼저 할 일이 생기면 위에 끼우고, 있던 일은 아래로 밀려요.

## 완료

- [x] 1-1 팀 상태 읽기 (GET /api/team) › 전체 정지가 아니면 › 전체 정지할 수 있고 다시 시작할 수 없다고 실려요. (server)
  - 검사: `crates/server/tests/round85.rs`
- [x] 1-2 팀 상태 읽기 (GET /api/team) › 전체 정지면 › 다시 시작할 수 있고 전체 정지할 수 없다고 실려요. (server)
  - 검사: `crates/server/tests/round85.rs`
- [x] 1-3 화면 형 파일 (web/src/api/types.gen.ts) › 서버 응답 형과 커밋된 화면 형 파일이 다르면 › 시험이 실패하고 다시 만드는 명령을 알려 줘요. (server)
  - 검사: `crates/server/tests/round85.rs`
- [x] 1-4 계좌 화면 팀 카드 (/account/) › 서버가 전체 정지할 수 있다고 하면 "전체 정지" 단추가 보여요. (server)
  - 검사: `crates/server/tests/web/account-team-server-values.test.ts`
- [x] 1-5 계좌 화면 팀 카드 (/account/) › 서버가 다시 시작할 수 있다고 하면 "다시 시작" 단추가 보여요. (server)
  - 검사: `crates/server/tests/web/account-team-server-values.test.ts`
- [x] 1-6 계좌 화면 팀 카드 (/account/) › 서버가 둘 다 할 수 없다고 하면 두 단추가 다 보이지 않아요. (server)
  - 검사: `crates/server/tests/web/account-team-server-values.test.ts`

## 확인요청에 남길 것

## 약속과 결정
