# 원본에서 가져온 것

가격인하는 Hermes Agent · OpenClaw · DeskRPG의 **동작**을 따라 만들었어요(코드는 옮기지 않아요). 모듈마다 무엇을 따랐고, 무엇을 왜 다르게 했는지 적어요. 자세한 원본 조사는 `docs/research/`에 있어요.

원본과 다르게 만들려면 까닭(사용자 결정 · 결정 번호)이 있어야 해요. 새로 다르게 한 것은 해당 모듈 아래에 이어 적어요.

### agent

- 따른 것: 한 턴이 도는 순서(끼어들기 확인 → 예산 → 준비 → 호출 → 도구 · 끝), 실행 전에 먼저 저장하기, 오류 횟수 상한, 오래 조용하면 깨우기 — `docs/research/agent-runtime-deep.md` 1장.
- 따른 것: 시스템 프롬프트 세 층(공통 · 담당 성격 · 팀 규칙) — `docs/research/agent-runtime-deep.md` 2장, `docs/research/deskrpg.md` 4-5.
- 따른 것: 팀 논의 방(처음은 지명, 그 뒤는 멘션. 3라운드 · 10글 · 6명) — `docs/research/agent-runtime-deep.md` 7장, `docs/research/hermes-agent.md` 6.5.
- 따른 것: 겹친 입력은 담당마다 8개까지 기다려요 — `docs/research/agent-runtime-deep.md` 9.1.
- 다르게 한 것: 한 프로그램 안에서 담당별 잠금을 써요. 도구 호출은 글 안의 JSON 형식이에요(결정 2026-11-16 12, 사용자). 점수 턴과 합의 점수는 원본에 없어요(결정 2026-11-16 15).

### ai

- 따른 것: Hermes의 공급자 구조와 API 키 인증 — `docs/research/hermes-agent.md` 4.1 · 4.3. 다시 시도 간격(2초부터 두 배 · 상한 60초 · 흔들기)도 원본대로예요.
- 따른 것: 구독은 OpenClaw의 `claude-cli` 방식 — `docs/research/cli-backend.md` 2 · 4 · 5장.
- 다르게 한 것: 구독 토큰을 API에 직접 보내지 않아요(Anthropic 금지). CLI는 도구 없는 한 번 호출만 써요(결정 2026-11-15).

### approval

- 따른 것: 승인은 기다림 → 승인 · 거절 · 답 없음 · 만료 중 한 번만 바뀌고, 모르는 답은 거절이에요. 실행 직전에 지문을 다시 비교하고 한 번만 써요 — `docs/research/triggers-approval-memory-deep.md` 3.2 · 3.4, `docs/research/openclaw.md` 2.2.
- 따른 것: 화면에 띄우고 답을 돌려보내기, 같은 요청 합치기 — `docs/research/deskrpg.md` 4-7, `docs/research/deskrpg-hermes-plugin.md` 4-1, `docs/research/hermes-agent.md` 5.2.
- 따른 것: 위험을 줄이는 쪽은 바로 — `docs/research/remote-access-security.md` 5.3.
- 다르게 한 것: 답이 없으면 줄여서 다시 점검해요(원본은 거절). 다시 켠 뒤에도 유효 시간 안의 승인은 유지해요(결정 2026-11-16 6). 실전 승격 · 규칙 개선 · 다시 시작도 승인 대상이에요.

### backup

- 따른 것: SQLite 백업, 목록 파일과 검증(경로 탈출 · 빠진 것 · 온전함), 깨지면 아무것도 쓰지 않기, 보존 일 7 · 주 4 · 월 12, 빈 폴더에만 되살리기 — `docs/research/triggers-approval-memory-deep.md` 6장, `docs/research/hermes-agent.md` 7.1 · 7.5, `docs/research/deskrpg.md` 5-1.
- 다르게 한 것: age로 암호화하고 비밀키는 빼요 — `docs/research/remote-access-security.md` 6.3. 되살린 뒤에는 멈춘 상태로 시작해요.

### channel

- 따른 것: 채널 · 페어링 · 1:1 대화만 받기, 글 길이와 나누기 — `docs/research/onboarding-messenger.md` 2.4 · 2.5 · 5장. 원본은 OpenClaw(채널 · 페어링 저장)와 Hermes(메신저 관문 · 페어링 잠금)예요.
- 다르게 한 것: 메신저로는 돈이 움직이는 승인을 받지 않아요(결정 2026-11-24 24 · 26) — `docs/research/onboarding-messenger.md` 2.6.

### data

- 원본에 없음(우리 고유): 원본들에는 재무 · 거시 · 공시 · 뉴스 자료가 없어요.
- 기준: 각 공식 API의 공개 명세(DART · 한국은행 ECOS · FRED · 네이버 뉴스)와, 판단 시점까지 알 수 있던 자료만 쓰기 — `docs/research/stock-investing-principles.md` 3장.

### exec

- 원본에 없음(우리 고유): 주문 실행은 원본에 없어요.
- 따른 것 하나: 실행하기 전에 먼저 저장하고, 저장에 실패하면 실행하지 않아요 — `docs/research/agent-runtime-deep.md` 1장.

### gate

- 따른 것: 실시간 이벤트 — `docs/research/deskrpg.md` 3-2. 서버와 스트리밍 전달 — `docs/research/hermes-agent.md` 5.2 · 5.3. 다시 잇기 — `docs/research/deskrpg-hermes-plugin.md` 3-4 · 5장. 로컬 접속 — `docs/research/remote-access-security.md`.
- 다르게 한 것: 실시간 연결은 WebSocket 하나와 REST로 단순하게 해요. 기본은 그 컴퓨터에서만 열고 밖은 접속 키로 들어와요. 처음 설정은 브라우저 화면이에요(사용자).

### journal

- 따른 것: 복기를 기억으로 남기기, 줄이기 전에 저장하기 — `docs/research/agent-runtime-deep.md` 6장, `docs/research/hermes-agent.md` 3.4 · 3.6, `docs/research/openclaw.md` 2.3. 하루 보고 — `docs/research/office-deep.md` 7-3.
- 원본에 없음(우리 고유): 쉬운 말 근거 요약, 실수 세기, 규칙 개선안의 냉각 기간(P15). 2층 팀 지침(결정 2026-11-24 30).

### knowledge

- 따른 것: 조각 나누기와 줄 번호 인용, 키워드 · 뜻 점수 합치기, 오래된 것 덜 쳐주기, 비슷한 결과 줄이기, 한글 검색, 결과가 없으면 조건 넓히기, 임베딩이 없으면 키워드만 — `docs/research/triggers-approval-memory-deep.md` 4장, `docs/research/openclaw.md` 2.3, `docs/research/hermes-agent.md` 3.5 · 7.1.
- 원본에 없음(우리 고유): 종목 · 기간 · 손익 조건으로 찾기. 임베딩은 내 컴퓨터의 Ollama예요(결정 2026-11-21 15).

### market

- 원본에 없음(우리 고유): 원본들에는 증권사 시세 기능이 없어요.
- 기준: 토스증권 공식 명세 — `docs/domain/external.md`의 "토스증권".

### notify

- 따른 것: 승인 웹 푸시, 조용한 시간 · 종류별 설정 — `docs/research/triggers-approval-memory-deep.md` 3.4(OpenClaw). 알림함 — `docs/research/office-deep.md` 7-4, `docs/research/deskrpg.md` 7-1. 폰 화면을 따로 묶기 — `docs/research/office-deep.md` 8-3 · 9-4.
- 따른 것: 위협과 보호 — `docs/research/remote-access-security.md` 5장. 웹 푸시 암호화는 표준(RFC 8291 · 8292)을 따라요.
- 다르게 한 것: 멈춤 · 접속 잠금 알림은 조용한 시간에도 바로 보내요(결정 2026-11-16 그 밖에 정한 것).

### office

- 따른 것: 장면 · 격자 · 자리 · 카메라 · 탭이 숨으면 멈추기 — `docs/research/office-deep.md` 1 · 2 · 9장, `docs/research/deskrpg.md` 7 · 9-2. 회의 모습 — `docs/research/office-deep.md` 3장, `docs/research/deskrpg.md` 6. 채팅 단계 — `docs/research/office-deep.md` 4장.
- 따른 것: 캐릭터 · 사무실 · 가구 자산은 원본 DeskRPG 것을 그대로 써요(결정 2026-11-24 13). 내 캐릭터는 방향키로 움직여요(결정 2026-11-24 17).
- 다르게 한 것: 회의 때 말풍선을 쓰고(결정 2026-11-24 16), 카메라는 돌지 않아요(결정 2026-11-24 18). 멘션하면 담당이 내 앞으로 모여요(결정 2026-11-24 29). 서버는 지도를 모르고 자리 이름만 보내요. 위치 저장은 1초 간격이에요(원본 66ms).

### paper

- 원본에 없음(우리 고유): 원본들에는 모의계좌가 없어요. 토스증권에 모의투자가 없어서 직접 만들었어요.
- 기준: 토스증권 주문 · 계좌 API의 모양과 시장 규칙 — `docs/research/stock-investing-principles.md` 5장.

### rules

- 원본에 없음(우리 고유): 원본들에는 매매 규칙 엔진이 없어요.
- 따른 생각 하나: 어떤 자동 승인 설정으로도 풀리지 않는 "바닥" 금지를 먼저 봐요 — `docs/research/triggers-approval-memory-deep.md` 3.4.
- 숫자의 근거: `docs/research/stock-investing-principles.md` 2.2 · 2.4 · 2.5 · 2.6 · 5장 · 8.1.

### secrets

- 따른 것: Hermes의 `.env` 파일 보관(위치 · 권한 · 한 번에 쓰기) — `docs/research/hermes-agent.md` 3.8 · 4.2 · 7.5.
- 다르게 한 것: 등록하기 전에 실제로 닿는지 확인하고, 실패한 키는 저장하지 않아요. 기록 · 화면에서 비밀값을 가려요.

### server

- 따른 것: 설치와 실행, 처음 설정 — `docs/research/install-and-cli.md`. 로컬 접속 — `docs/research/remote-access-security.md`. CLI 조립 — `docs/research/cli-backend.md` 5.6 · 5.7. 설치 마법사 · 메신저 — `docs/research/onboarding-messenger.md`.
- 다르게 한 것: 설치 스크립트가 셸 설정을 고치지 않고 안내만 해요(결정 2026-11-24 27). 체험판이 있어요(결정 2026-11-24 36).

### store

- 따른 것: Hermes `state.db`의 저장 방식 — `docs/research/hermes-agent.md` 3.5 · 7.1. 이벤트 기록과 다시 잇기 — `docs/research/deskrpg-hermes-plugin.md` 3-4.
- 다르게 한 것: SQLite 파일 하나예요. 더 새 판의 파일은 열지 않아요(원본은 열어요 — 우리 쪽이 더 안전해서). 감사 기록은 지우지 않아요(결정 2026-11-24 31).

### template

- 따른 것: 템플릿은 설정 묶음을 통째로 고르고 사본 위에서 값을 바꾸는 것 — `docs/research/hermes-agent.md` 3.8, `docs/research/deskrpg.md` 5-3, `docs/research/deskrpg-hermes-plugin.md` 4-1 · 4-2 · 4-5.
- 원본에 없음(우리 고유): 값과 상한. 기본값은 `docs/research/stock-investing-principles.md` 8.1 · 8.2 · 9장의 추정값이에요.

### trigger

- 따른 것: 도는 순서(잠금 → 전체 정지 확인 → 다시 읽기 → 기한 판정 → 먼저 옮기고 실행), 놓친 회차는 한 번만 — `docs/research/triggers-approval-memory-deep.md` 1.1, `docs/research/hermes-agent.md` 6.1.
- 따른 것: 같은 작업은 하나만 돌고, 다시 켜면 돌던 것은 중단으로 닫아요. 오류가 이어지면 점점 늦추고 10번이면 꺼요. 대기열 상한과 중복 합치기 — `docs/research/triggers-approval-memory-deep.md` 1.2 · 2.2, `docs/research/openclaw.md` 2.1.
- 원본에 없음(우리 고유): 장 시간 밖 따라잡기, 시세 조건 다시 걸기, 휴장일(결정 2026-11-16 20 · 21).
