# 계좌 응답의 형과 판정을 서버가 정하기 진행

> 전체 9개 중 9개 완료. 남은 일이 없어요.

## 남은 일

위에서부터 해요. 먼저 할 일이 생기면 위에 끼우고, 있던 일은 아래로 밀려요.

## 완료

- [x] 1-7 계좌 화면 (/account/) › 낙폭 막대는 서버가 보낸 비율만큼 채워져요. (server)
  - 검사: `crates/server/tests/web/account-server-values.test.ts`
- [x] 1-8 계좌 화면 (/account/) › 오늘 손익의 빛깔은 서버가 보낸 오름내림을 따라요. (server)
  - 검사: `crates/server/tests/web/account-server-values.test.ts`
- [x] 1-9 계좌 화면 (/account/) › 보유 표의 손익 빛깔은 서버가 보낸 오름내림을 따라요. (server)
  - 검사: `crates/server/tests/web/account-server-values.test.ts`
- [x] 1-1 계좌 읽기 (GET /api/account) › 보유 종목의 지금 값을 받았으면 › 보유 줄에 평가 손익의 오름내림(up · down · flat)이 실려요. (server)
  - 검사: `crates/server/tests/round83.rs`
- [x] 1-2 계좌 읽기 (GET /api/account) › 보유 종목의 지금 값을 아직 못 받았으면 › 보유 줄의 오름내림이 비어 있어요. (server)
  - 검사: `crates/server/tests/round83.rs`
- [x] 1-3 계좌 읽기 (GET /api/account) › 통화마다 평가액 줄에 오늘 손익의 오름내림이 실려요. (server)
  - 검사: `crates/server/tests/round83.rs`
- [x] 1-4 계좌 읽기 (GET /api/account) › 낙폭 한도를 알면 › 낙폭 ÷ 한도 비율이 0과 1 사이로 잘려 실려요. (server)
  - 검사: `crates/server/tests/round83.rs`
- [x] 1-5 계좌 읽기 (GET /api/account) › 낙폭 한도를 모르면 › 낙폭 비율이 비어 있어요. (server)
  - 검사: `crates/server/tests/round83.rs`
- [x] 1-6 화면 형 파일 (web/src/api/types.gen.ts) › 서버 응답 형과 커밋된 화면 형 파일이 다르면 › 시험이 실패하고 다시 만드는 명령을 알려 줘요. (server)
  - 검사: `crates/server/tests/round83.rs`

## 확인요청에 남길 것

- 인계(2026-12-11): 시험(round83.rs 1-1~1-6 · web/account-server-values.test.ts 1-7~1-9)과 뼈대(Trend::of·drawdown_ratio는 None, web_types는 빈 글)를 커밋했고 red 잠금(task test)은 아직이에요 — 잠금 기록은 .git/pi-dev라 이 컴퓨터에만 있어요. 남은 일: 1) 할 일마다 task test로 red 잠금 2) account.rs의 json!을 Serialize·TS 구조체(AccountReply·CashLine·HoldingLine·EquityLine, 십진수는 글자로 내는 newtype Dec, ts(type=string)·string|null)로 바꾸고 holding에 trend, equity에 day_trend·drawdown_ratio(drawdown_pct/한도, 0~1 자르기, 소수 넷째 자리, 한도 0 이하 null) 3) web_types()가 Trend·CashLine·HoldingLine·EquityLine·AccountReply의 decl(&Config::new())에 export를 붙여 잇기, PI_WRITE_WEB_TYPES=1로 web/src/api/types.gen.ts 만들기 4) web account/model.ts 손 형을 생성 형으로, drawdownRatio 지우고 view.ts가 drawdown_ratio·day_trend·trend를 쓰게 5) task done · verify --affected · move · close. 실행기 selftest 재확인도 남음(앞 실행은 도중 파일 변경으로 저장소 변경 확인에서 멈춤).
- 시험 잠금을 풀고 고침: crates/server/tests/round83.rs (1-1, 1-2, 1-3, 1-4, 1-5, 1-6) — 1-1 시험의 오름 시세 130,000원이 목표가(110,000원)를 넘어 보유가 팔려 줄이 사라진다 — 손절가와 목표가 사이(97,000 · 105,000원)로 고친다

## 약속과 결정
