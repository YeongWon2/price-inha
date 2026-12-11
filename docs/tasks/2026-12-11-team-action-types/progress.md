# 다시 시작 · 정지 결과 형을 서버로 진행

> 전체 6개 중 6개 완료. 남은 일이 없어요.

## 남은 일

위에서부터 해요. 먼저 할 일이 생기면 위에 끼우고, 있던 일은 아래로 밀려요.

## 완료

- [x] 1-1 다시 시작 (POST /api/team/restart) › 필수 키를 다시 등록하지 않았으면 › 거절 까닭과 키를 먼저 등록하라는 안내 글이 실려요. (server)
  - 검사: `crates/server/tests/round86.rs`
- [x] 1-2 다시 시작 (POST /api/team/restart) › 팀이 멈춰 있지 않으면 › 거절 까닭과 "팀이 멈춰 있지 않아요" 안내 글이 실려요. (server)
  - 검사: `crates/server/tests/round86.rs`
- [x] 1-3 전체 정지 (POST /api/team/stop) › 이미 전체 정지면 › 거절 까닭과 "이미 전체 정지예요" 안내 글이 실려요. (server)
  - 검사: `crates/server/tests/round86.rs`
- [x] 1-4 화면 형 파일 (web/src/api/types.gen.ts) › 서버 응답 형과 커밋된 화면 형 파일이 다르면 › 시험이 실패하고 다시 만드는 명령을 알려 줘요. (server)
  - 검사: `crates/server/tests/round86.rs`
- [x] 1-5 계좌 화면 팀 카드 (/account/) › 전체 정지가 거절되면 › 서버가 보낸 안내 글이 그대로 보여요. (server)
  - 검사: `crates/server/tests/web/account-action-server-values.test.ts`
- [x] 1-6 계좌 화면 팀 카드 (/account/) › 다시 시작이나 전체 정지가 거절됐는데 서버 안내 글이 없으면 › "서버가 받지 않았어요"가 보여요. (server)
  - 검사: `crates/server/tests/web/account-action-server-values.test.ts`

## 확인요청에 남길 것

## 약속과 결정
