# 히스토리 목록 응답 형을 서버로 진행

> 전체 7개 중 7개 완료. 남은 일이 없어요.

## 남은 일

위에서부터 해요. 먼저 할 일이 생기면 위에 끼우고, 있던 일은 아래로 밀려요.

## 완료

- [x] 1-1 매매 목록 (GET /api/trades) › 논의가 지켜보기로 끝난 매매면 › 끝난 논의 칸에 까닭 코드에 맞는 쉬운 말 글이 실려요. (server)
  - 검사: `crates/server/tests/round88.rs`
- [x] 1-2 매매 목록 (GET /api/trades) › 논의가 오류로 끝난 매매면 › 끝난 논의 칸에 오류 까닭에 맞는 쉬운 말 글이 실려요. (server)
  - 검사: `crates/server/tests/round88.rs`
- [x] 1-3 매매 목록 (GET /api/trades) › 서버가 모르는 까닭 코드면 › 까닭 글은 비어(null) 실려요. (server)
  - 검사: `crates/server/tests/round88.rs`
- [x] 1-4 매매 하나 · 근거 (GET /api/trades/{id} · 근거 경로) › 논의가 끝난 매매면 › 끝난 논의 칸에 목록과 같은 까닭 글이 실려요. (server)
  - 검사: `crates/server/tests/round88.rs`
- [x] 1-5 화면 형 파일 (web/src/api/types.gen.ts) › 서버 응답 형과 커밋된 화면 형 파일이 다르면 › 시험이 실패하고 다시 만드는 명령을 알려 줘요. (server)
  - 검사: `crates/server/tests/round88.rs`
- [x] 1-6 끝난 논의 줄 (/history/ · 사무실 근거 카드) › 서버가 까닭 글을 보내면 › 앞 글 뒤에 서버 글이 그대로 이어져 보여요. (server)
  - 검사: `crates/server/tests/web/history-server-values.test.ts`
- [x] 1-7 끝난 논의 줄 (/history/ · 사무실 근거 카드) › 서버 까닭 글이 비어 있으면 › 앞 글("지켜봄" · "논의가 끝나지 못함")만 보여요. (server)
  - 검사: `crates/server/tests/web/history-server-values.test.ts`

## 확인요청에 남길 것

## 약속과 결정
