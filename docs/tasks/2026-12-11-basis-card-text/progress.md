# 근거 카드 글을 서버가 정해 보내기 진행

> 전체 13개 중 13개 완료. 남은 일이 없어요.

## 남은 일

위에서부터 해요. 먼저 할 일이 생기면 위에 끼우고, 있던 일은 아래로 밀려요.

## 완료

- [x] 1-1 근거 카드 (GET /api/trades/{id}/basis · 매매 하나의 근거 칸) › 담당이 의견을 냈으면 › 방향 글("강세" · "약세" · "중립")이 실려요. (server)
  - 검사: `crates/server/tests/round89.rs`
- [x] 1-2 근거 카드 (GET /api/trades/{id}/basis · 매매 하나의 근거 칸) › 담당이 의견을 냈으면 › 확신도 글("낮음" · "보통" · "높음")과 막대 칸 수(1~3)가 실려요. (server)
  - 검사: `crates/server/tests/round89.rs`
- [x] 1-3 근거 카드 (GET /api/trades/{id}/basis · 매매 하나의 근거 칸) › 담당이 의견을 냈으면 › 보는 기간이 있으면 "보는 기간 20거래일" 같은 글이 실려요. (server)
  - 검사: `crates/server/tests/round89.rs`
- [x] 1-4 근거 카드 (GET /api/trades/{id}/basis · 매매 하나의 근거 칸) › 담당이 의견을 냈으면 › 보는 기간이 없으면 "보는 기간 없음" 글이 실려요. (server)
  - 검사: `crates/server/tests/round89.rs`
- [x] 1-5 근거 카드 (GET /api/trades/{id}/basis · 매매 하나의 근거 칸) › 담당이 의견을 냈으면 › 이유가 비었으면 이유 글은 "없음"으로 실려요. (server)
  - 검사: `crates/server/tests/round89.rs`
- [x] 1-6 근거 카드 (GET /api/trades/{id}/basis · 매매 하나의 근거 칸) › 담당이 기권했으면 › 방향 글은 "기권", 확신도 글은 "없음", 막대 칸 수는 0으로 실려요. (server)
  - 검사: `crates/server/tests/round89.rs`
- [x] 1-7 근거 카드 (GET /api/trades/{id}/basis · 매매 하나의 근거 칸) › 팀장 요약 기록이 있으면 › 팀장 결정 글("사기" · "팔기" · "지켜보기")이 실려요. (server)
  - 검사: `crates/server/tests/round89.rs`
- [x] 1-8 근거 카드 (GET /api/trades/{id}/basis · 매매 하나의 근거 칸) › 찬반 수를 세었으면 › "강세 n · 약세 n · 중립 n · 기권 n" 글이 실려요. (server)
  - 검사: `crates/server/tests/round89.rs`
- [x] 1-9 근거 카드 (GET /api/trades/{id}/basis · 매매 하나의 근거 칸) › 자료 이름이 있으면 › 겹친 이름은 한 번만 " · "로 이은 글이 실려요. (server)
  - 검사: `crates/server/tests/round89.rs`
- [x] 1-10 근거 카드 (GET /api/trades/{id}/basis · 매매 하나의 근거 칸) › 자료 이름이 없으면 › 자료 글은 "없음"으로 실려요. (server)
  - 검사: `crates/server/tests/round89.rs`
- [x] 1-11 화면 형 파일 (web/src/api/types.gen.ts) › 서버 근거 카드 형과 커밋된 화면 형 파일이 다르면 › 시험이 실패하고 다시 만드는 명령을 알려 줘요. (server)
  - 검사: `crates/server/tests/round89.rs`
- [x] 1-12 근거 카드 그리기 (/history/ 매매 하나 · 사무실 근거 패널) › 서버가 줄 글을 보내면 › 담당 줄에 서버 글이 그대로 보여요. (server)
  - 검사: `crates/server/tests/web/basis-server-text.test.ts`
- [x] 1-13 근거 카드 그리기 (/history/ 매매 하나 · 사무실 근거 패널) › 서버가 줄 글을 보내면 › 팀장 칸 · 찬반 수 · 자료 줄에 서버 글이 그대로 보여요. (server)
  - 검사: `crates/server/tests/web/basis-server-text.test.ts`

## 확인요청에 남길 것

- 시험 잠금을 풀고 고침: crates/server/tests/round89.rs (1-1, 1-10, 1-11, 1-2, 1-3, 1-4, 1-5, 1-6, 1-7, 1-8, 1-9) — 시험 발판이 담당 점수에 없는 담당 의견을 넣어 저장이 거절됐다(InvalidOpinion) — 모든 의견 담당에 점수를 준다

## 약속과 결정
