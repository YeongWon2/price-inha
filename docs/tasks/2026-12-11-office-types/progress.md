# 사무실 화면 응답 형을 서버로 진행

> 전체 4개 중 4개 완료. 남은 일이 없어요.

## 남은 일

위에서부터 해요. 먼저 할 일이 생기면 위에 끼우고, 있던 일은 아래로 밀려요.

## 완료

- [x] 1-1 접속 스냅샷 (GET /api/office) › 사무실을 열면 › 담당 줄 · 기다리는 응답 · 마지막 번호 · 기다리는 승인 칸이 지금과 같은 이름으로 실려요. (server)
  - 검사: `crates/server/tests/round91.rs`
- [x] 1-2 접속 스냅샷 (GET /api/office) › 기다리는 승인이 있으면 › 승인 줄에 담당 · 번호 · 만든 시각 · 요약 · 짧은 코드만 실려요. (server)
  - 검사: `crates/server/tests/round91.rs`
- [x] 1-3 말하기 (POST /api/office/chat) › 담당에게 말하면 › 응답 객체가 지금과 같은 칸 이름(`requestId` · `status` 등)으로 와요. (server)
  - 검사: `crates/server/tests/round91.rs`
- [x] 1-4 화면 형 파일 (web/src/api/types.gen.ts) › 서버 사무실 응답 형과 커밋된 화면 형 파일이 다르면 › 시험이 실패하고 다시 만드는 명령을 알려 줘요. (server)
  - 검사: `crates/server/tests/round91.rs`

## 확인요청에 남길 것

## 약속과 결정
