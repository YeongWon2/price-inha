# server 모듈 (조립 · 실행 파일)

실행 파일 `price-inha`, 폴더 `crates/server/`. 모든 모듈을 쓸 수 있는 유일한 곳이고, 실행 파일은 이것 하나다.
2026-11-16에 gate 모듈에서 떼어 냈다(사용자 승인, `docs/dev/decisions.md` 2026-11-16 2번). 1~8차의 조립 작업 기록은 `docs/dev/modules/gate.md`의 "price-inha(실행 파일)가 만드는 것"과 2~8차 절에 있다. 잠긴 테스트(`crates/server/tests/`)는 그때 것을 그대로 이어받고, `red/server` 태그로 잠근다.

## 원본 동작 근거

- 대조표: `docs/dev/conformance.md` 4장 "접속 관문 · 실시간 연결 · 설정"(처음 설정 · 실행).
- 설치와 실행, 처음 설정: `docs/research/install-and-cli.md`. 로컬 접속: `docs/research/remote-access-security.md`. CLI 백엔드 조립: `docs/research/cli-backend.md` 5.6 · 5.7.
- 각 차수가 잇는 모듈의 원본 근거는 그 모듈의 지시서를 따른다.

## 앞으로의 차수 (로드맵 W5 — 옛 `docs/dev/roadmap.md`, git 기록)

아래를 차수마다 **테스트로 먼저 쓰고** 구현한다. 새 테스트는 새 최상위 테스트 파일에 쓴다(잠긴 파일은 고치지 않는다).

### 1차: 규칙 · 주문 · 템플릿 · 멈춤 · 승인 잇기
- T6 · T7 · T8 · T13 · T14 연결: rules에만 `CheckAuthority`를 건넨다, exec · approval · template를 잇는다, 손실 · 멈춤 판단을 store 전이로.
- T18: tracing 출력에 가리기를 건다.
- C8 · C16 · E9, E19(쉬는 날에는 손절 · 청산만), V5 · V7~V9 · V31.
- gate 8차 검토의 참고: `App::shutdown` 문서 주석에 "도는 AI 고르기의 CLI 확인(최대 30초)만큼 끄기가 늦어질 수 있다"는 상한을 적는다.
- 체크포인트: V5~V9 · V24~V31 · V42~V45.

### 2차: 에이전트 · 자료 · 트리거 · 복기 잇기
- T9 · T10 · T11 · T12 · T15 연결.
- 체크포인트: V1~V4 · V16~V21 · V32~V36.

### 3차: 검색 · 백업 · 사무실 · 폰 잇기
- T16 · T19 · T20 · T21 · T22 연결, 각 크레이트의 `web_assets()`를 경로에 단다.
- V47(하루 동안 비밀이 어디에도 새지 않는 시험), V52.
- 체크포인트: V10~V15 · V22 · V23 · V37~V41 · V46~V52.

## 하지 않는 것

실제 증권사로 주문 보내기, 다른 모듈의 로직을 여기서 다시 만들기(조립만 한다).

## 테스트 주의

서버를 `127.0.0.1:0`에 띄워 실제 HTTP · 웹소켓으로 확인한다. 실행 파일 테스트는 임시 보관 폴더와 `--demo`로 띄운다. 실제 증권사 · AI 서버를 부르지 않는다.

## 필수 번호

D2 D11 C2 C15 E3 M6 V6 V31 V32 N6 N8 E38 C3 C16 E4 V46 V51 D1

## 트리거를 조립할 때 (trigger 3차 검토의 참고)

- `Trigger::settle()`을 `select!` 같은 취소될 수 있는 자리에 두지 않는다. 끝난 결과는 `drain_finished()`로 가져가고, 가져갈 때 tick을 한 번 깨워 실행이 끝난 작업의 기한 회차가 늦지 않게 한다.

## 사무실 화면을 조립할 때 (office 1차 · gate 9차 검토의 참고)

- 경로: `GET /api/office` → `{agents, pending, last_seq}`(마지막 번호를 **먼저** 읽고 `agents()` · `pending_responses()`를 읽는다), `POST /api/office/chat` 몸통 `{room, agent, text, sourceMessageId}`. 글 길이 상한 500자, 같은 기기 2초 간격, `sourceMessageId` 길이 상한(원본 값).
- 채팅 응답 타임아웃(무응답 180초 · 전체 600초)과 취소를 에이전트 조립에서 건다.
- 팀 방의 사용자 글도 이벤트로 낸다(다른 화면 · 새로 고침에서 질문이 보이게).
- 다른 기기에서 키를 넣는 화면: 원격은 세션 없이 401이므로 키 입력만 하는 작은 공개 쪽을 따로 둔다.

### 1차 보강 (1차 검토 되돌림)

- 그날 시작 평가액과 계좌 최고 평가액을 저장소에 남기고 열 때 되읽는다. 다시 켜도 하루 손실 한도(P3) · 최대 낙폭 전체 정지(P4)의 기준이 바뀌지 않는다. 최고 평가액은 처음 돈 아래로 내려가지 않는다. 시험: 손실을 낸 뒤 앱을 다시 띄워 남은 한도만큼만 더 잃으면 멈춘다.
- 기록 가리기는 App과 같은 비밀 보관소(`Arc`)를 쓴다. 실행 중에 등록한 키도 표준 오류 · 기록에서 가려진다(E38 · N8). 시험: 띄운 뒤 키를 등록하고 그 값을 tracing으로 찍으면 가려진다.
- 승인 길(`run_approved`)도 쉬는 날(E19) 검사를 한다: 쉬는 날로 정한 뒤에 승인된 사는 주문 · 익절은 내지 않는다.
- 참고(되돌림 아님, 2차 이후): 다시 켠 뒤 기다리던 승인은 막힘으로 정리하고 답은 `content_changed` 대신 막힘 사유로; 점검과 제출 사이 팀 상태 변화(`team_turn`); 쉬기 결정 사유를 "장 마감" 대신 맞는 사유로.
- 1차 보강 검토 참고: `take_payload`가 저장 전에 '남긴 것'으로 표시해 `append_at` 실패 때 다음 변화까지 다시 남기지 않는다(저장 성공 뒤 표시로). `TradingWiring::default`와 `default_wiring` 중복.

### 2차 보강 (2차 검토 되돌림)

- 개선안 승인은 승인 때의 지금 규칙(current)과 개선안의 after로 `pi_journal::increases_risk`를 **다시** 판정하고, 위험하면 냉각으로 보낸다(journal `approve` · `approve_as_risky`와 같은 길, 가능하면 journal의 `approve`를 그대로 부른다). 시험: 같은 규칙에서 낸 개선안 둘 중 한도를 좁히는 것을 먼저 반영한 뒤 다른 것을 승인하면 냉각중이 되고 한도가 넓어지지 않는다.
- 담당 모델 기본값은 지금 모델 `claude-sonnet-5-5`로 바꾼다(조정자 결정, 사용자가 고르는 설정은 다음 차수 후보).
- 참고(되돌림 아님): 거절 경로가 승인 모듈 거절 답의 오류를 버림(`let _`); `proposal_notices`가 이벤트를 매번 처음부터 읽음; 종목 → DART 고유번호 표가 비어 실행 파일은 공시 논의를 안 함; V32 거래량 · V35 뉴스 미덮음; 트리거 단조 시계가 실제 `Instant`.
- 2차 보강 검토 참고: `trading.params()`가 없음 · 오류이면 승인을 쓰지 않은 채 "rejected/not_found"로 답한다(승인은 남음).

### 4차 후보 (모듈 2차 검토에서)

- `team/tools.rs`의 `submit_order_draft`가 `OrderDraft.ai_quantity` · `ai_price`를 rules 요청에 넘긴다(P7 작은 쪽, 지금은 None).
- 실행 파일에 백업 설정(저장소 이름 · 수신자 공개키) 화면, 원격 기기의 키 입력용 작은 공개 쪽, 지식 검색을 에이전트 도구로 등록, 종목 → DART 고유번호 표 채우기.
- V47 하루 시험에 tracing 출력과 백업 묶음도 넣는다. 사무실 채팅 간격 표(`sent`)를 오래된 것부터 지운다.

### 후보 일괄 처리 때 다른 모듈에서 넘어온 것 (5차)
- 손절 감시 조립: 시세마다 `exec.stop_hits` → `stop_draft` → `rules::check` → `issue` → `sell(StopLoss)`. 이상 감지 뒤 팀 상태 바꾸기.
- 되살리기를 `pi_backup::restore_in`으로 옮겨 임시 폴더를 넘긴다.
- journal · agent가 가린 글만 knowledge에 넘기는지 확인(M7). 자동 회상은 `recall_by_condition`.
- 손절 주문 안은 시장가 · 상품 모름(exec 3차 결정). agent가 AI 손절값을 통화 최소 단위(미국 센트)로 넣는지 확인.
- `Notifier::release_held()`를 조용한 시간이 끝날 때와 구독이 생길 때 부른다.
- 폰 화면이 가정한 경로(/api/push/key, /api/push/subscribe, /api/notices, /api/approvals/{id}/approve|reject, /api/daily-summary)를 서버 경로와 맞춘다.
- 사무실 스냅샷은 `last_seq`를 먼저 읽고 `agents()` · `pending_responses()`를 읽는다.
- notify 시험용 `redirect_to`를 시험 전용 feature로 묶는다(server Cargo.toml · 시험).
- 점검 표시: `trading/order.rs`의 `pi_rules::issue`를 `issue_for_trade(&authority, passed, trade.0)`으로 바꾸고, 사는 수량을 `set_trade_quantity`로 저장한다. 그 뒤 exec가 묶이지 않은 표시(`None`)도 막도록 exec 잠긴 시험 도우미(`common.rs` permit)를 묶인 표시로 바로잡는다.
- store 방 로그 마지막 번호 조회 API가 생기면 agent가 쓴다(지금은 500줄씩 읽음).

## 5차 작업 (후보 일괄 처리)
- 끝남: 테스트: crates/server/tests/round12/. "4차 후보"와 "다른 모듈에서 넘어온 것(5차)"을 처리했다(store 방 로그 마지막 번호 A… — 커밋 —(red) · —(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 6차 작업 (마지막 차수 검토 참고)
- 끝남: /keys · POST /api/remote/keys HTTP 경로 시험: 세션 없이 401, 다른 출처 POST 거부, 세션이면 등록되고 답에 값이 없다. — 커밋 f7b1ee0(red) · 68f68f6(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 7차 작업 (6차에서 드러난 빈틈: 접속 키 조립)
- 끝남: gate 9차(T17)가 만든 GateServer::access_keys()(AccessKeys)를 조립한다. 이미 이어진 것은 확인만 하고 빠진 것만 한다. — 커밋 6037e9d(red) · 6868da8(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 8차 작업 (바깥 키 칸 등록 · 접속 키 다듬기)
- 끝남: 사용자 말: "외부에서 가져와야 되는 키값들은 설정에 비밀값으로 넣을 수 있게 기능을 만들면 돼." — 커밋 fe2be6b(red) · —(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 9차 작업 (홈서버 · 미니 PC · VPN — 2026-11-21 결정 10번)
- 끝남: 사용자 말: "홈서버나 미니 PC VPN같은 환경에서 가능하게끔 되어야해 … 오픈클로나 헤르메스처럼". 화면 없는 컴퓨터에서 SSH로 설치 · 설정하고, 서비스… — 커밋 ea1aab5(red) · —(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 10차 작업 (2026-11-21 발표 자료 대조 — 모듈 잇기)
- 끝남: 9차(홈서버) 뒤에 한다. 모듈 차수(market 7 · data 4 · secrets 8 · rules 4 · template 9 · agent 9 · tri… — 커밋 d489c81(red) · f5564a7(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 11차 Vite 이전 (2026-11-23, 결정 1 · 결정 1 자리 조정)
- 끝남: 화면을 손으로 쓴 HTML/JS에서 Vite + TypeScript 다중 페이지로 옮긴다. 동작과 경로는 지금 그대로 — 이 차수는 옮기기이고, 새 화면은 사무… — 커밋 3957cd8(red) · c08b76d(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 12차 옛 화면 시험 옮기기 (2026-11-24, office · notify 옛 화면 정리와 함께)
- 끝남: office · notify 크레이트의 옛 화면 시험을 지우면서 화면 쪽 동작을 보는 시험이 빠진다. 같은 뜻을 server 화면 시험으로 옮긴다(동작은 이미 … — 커밋 e2dc98a(red) · a5ca033(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 13차 흔들리는 시험 넷 (2026-11-24 조정자, 사용자 "알아서 추천대로", QMIT 결정 7)
- 끝남: 원인 조사(부하 아래 재현 · 계측): 셋은 시험 쪽, 하나는 구현 쪽. — 커밋 53b9e02(red) · 9ca441d(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 14차 손실 기준 저장 순서 (2026-11-24 조정자, 13차 N3 참고 — 안전)
- 끝남: books()는 marks 잠금 안에서 저장할 손실 기준을 꺼내고(take_payload) 잠금을 푼 뒤에 저장한다(save_basis). 장부 셈 둘이 동시에… — 커밋 a2fdbfb(red) · 21ee3c4(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 15차 남은 후보 (2026-11-24 조정자, 사용자 "남은 후보 진행해" · "알아서 추천대로")
- 끝남: 7 · 11 · 12 · 13 · 14차 검토 참고에 남은 후보 가운데 server 화면 · 머리 · 시험 보강을 묶는다. 원본에 없는 우리 화면 동작이다(원본… — 커밋 fbd4f2b(red) · c2351a3(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 16차 남은 후보 — 안전 (2026-11-24 조정자, 결정 12 · 사용자 "다음 이어서 작업해")
- 끝남: 10b · 10c 검토 참고에 남은 server 쪽 안전 후보. exec 9차의 Executor::forget_pending_sell을 쓴다. — 커밋 282653a(red) · 66816c0(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 17차 16차 검토 참고 — 안전 (2026-11-24 조정자, 사용자 "알아서 이어서 할 일 진행해")
- 끝남: 새로 내기는 낸 뒤에 지운다: 낡은 손절 · 청산 대기를 새로 낼 때 대기를 먼저 지우지 않는다. 지금 남은 수량으로 같은 목적의 sell을 먼저 내고(실행기는… — 커밋 4cac6a3(red) · ca65400(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 18차 흔들리는 새 시험 (2026-11-24 조정자, 동작 잠금 — 구현은 그대로)
- 끝남: 전체 시험을 돌리면 16 · 17차 round22 시험이 가끔 실패한다. 병렬 12개로 되풀이하면(조정자 측정) hold_off::최대_손실로_전체_정지가_되면… — 커밋 e772fe3(red) · —(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 19차 15 · 17차 검토 참고 (2026-11-24 조정자, 사용자 "푸쉬하고 이어서 진행")
- 끝남: 15차 N3 · 17차 N3가 남긴 참고 가운데 동작이 틀린 것과 시험 빈틈. 돈이 움직이는 판단은 바꾸지 않는다. — 커밋 e618abd(red) · e39312b(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 20차 사무실을 원본 자산으로 (2026-11-24 조정자, 결정 13 · 사용자 "원본 캐릭터 · 사무실 · 배경을 그대로")
- 끝남: 지금 3D 사무실은 캐릭터 · 가구를 코드 도형으로 그린다. 원본 DeskRPG는 외형 50종 GLB 캐릭터(서기 · 걷기 · 앉기 애니메이션)와 배경 · 가구… — 커밋 538f97c(red) · 7e3a02d(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 21차 남은 후보 — 돈 · 안전 (2026-11-24 조정자, 결정 9 · 14, 사용자 "남은 작업들 다 진행해")
- 끝남: 위험을 키우는 템플릿 값 바꾸기는 승인 · 냉각을 거친다(결정 9, R14-1 · E28): adjust_template이 pi_template::plan_ad… — 커밋 89cde16(red) · 2cb7cde(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 22차 사무실에서 팀의 대화가 보인다 (2026-11-24 조정자, 사용자 "서로 대화하는 게 보여야" · "남은 일 한 개도 없이")
- 끝남: 지금 담당들의 논의 글(방 로그 message.member — 종목 논의 방 trade-<번호>, 하루 판단 방 day)은 저장소에만 남고 사무실 화면에 오지 … — 커밋 cab8fda(red) · a2a097b(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 23차 사무실 이름표 · 말풍선을 원본대로 (2026-11-24 조정자, 사용자 "말풍선이 조금 이상한데" · "DeskRPG 레퍼런스 조사해서 디테일을 잡자" · "맞춰")
- 끝남: 22차 화면을 원본 화면(README GIF)과 나란히 보니 다르다. 원본 근거는 docs/research/deskrpg.md 11절(수치) · 10절(동작)이… — 커밋 a5467c3(red) · 8931403(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 24차 시연 모드에서 팀이 실제로 돈다 (2026-11-25 조정자, 결정 17 — e2e 준비 중 발견)
- 끝남: 근거: docs/product/stock-team/additions.md R2-3 · D14 · C33 · E56 · N19 · V54 · T35(차수 표 1번… — 커밋 7b632fb(red) · 3fcf75d(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 25차 사무실 다듬기 — 순한 카메라 · 읽히는 판단 글 · 시연의 속도 (2026-11-25 조정자, 결정 18 · 24차 화면 확인)
- 끝남: 24차를 실제 서버(시연 모드)로 보니 세 가지가 어색하다. — 커밋 c74019e(red) · e7516b3(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 26차 공통 메뉴 · 디자인 토큰 · 관리 화면 틀 (2026-11-25 조정자, 결정 17 — 사용자 "설정값들 볼 수 있는 페이지" · "디자인 잘해줘" · "vite로 웹을 가볍게")
- 끝남: 근거: additions.md R18-1~3 · N21 · V75~V77 · T36(차수 표 2번), F12. — 커밋 c74019e(red) · e7516b3(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 27차 템플릿 화면 (2026-11-25 조정자, 결정 17 — 스펙 R10-1 · R10-2 · R11-2 · F6)
- 끝남: 근거: docs/product/stock-team/additions.md C28 · E58 · V79 · V80 · V81 · T39(차수 표 4번), 스펙 F… — 커밋 0d14d64(red) · 1db5ed7(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 28차 규칙 화면 (2026-11-25 조정자, 결정 17 — 스펙 R7-3 · F5-8)
- 끝남: 근거: additions.md C29 · V82 · T39(차수 표 5번), 스펙 F5(복기 · 개선안), backlog 묶음 F 마지막 줄(승인 카드로 개선안… — 커밋 4a21696(red) · aa3e8ad(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 29차 히스토리 화면 (2026-11-25 조정자, 결정 17 — 스펙 R6-3 · R4-3 · F7-7 · F7-9)
- 끝남: 근거: additions.md C30 · V83 · V84 · T39(차수 표 7번). 아래 조회는 준비돼 있다: store 18차(trade_page · tr… — 커밋 079ac88(red) · dbbd14e(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 30차 계좌 · 운용 화면 (2026-11-25 조정자, 결정 17 — 스펙 R3-1 · R3-3 · R16-5 · F1-6)
- 끝남: 근거: additions.md C31 · V85 · V86 · T39(차수 표 8번). 지금 있는 GET /api/team · POST /api/team/res… — 커밋 ae97502(red) · 4d82aa0(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 31차 설정 화면 보강 (2026-11-25 조정자, 결정 17 — 스펙 R18-4 · R16-4)
- 끝남: 근거: additions.md R18-4 · C32 · V78 · T39(차수 표 9번), server 9차 후보. — 커밋 9ce7332(red) · 67b189d(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 32차 내 캐릭터 · 방향키 이동 · 카메라 따라가기 · 다가가 말 걸기 (2026-11-25 조정자, 결정 17 — 사용자 "내 캐릭터도 있으면 좋을 듯. 키보드로 움직일 수 있게" · "키보드는 방향키로" · "진짜 게임처럼")
- 끝남: 근거: docs/product/stock-team/additions.md R5-4 · F10 기본 흐름 1~7 · 2a · 2b · 2c · 2d · 3a · … — 커밋 0798603(red) · 62b5137(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 33차 멘션 · 전체 공지 · 담당 부르기 (2026-11-25 조정자, 결정 17 — 사용자 "채팅에서 멘션 가능하게" · "팀방에서는 전체 공지사항을 전달할 수 있게")
- 끝남: 근거: docs/product/stock-team/additions.md R5-6~8 · R17 · F10 대안 4a~4e · 7a · F11 · C18 · C… — 커밋 6acdf88(red) · 77104bf(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 34차 승인 ✋ 말풍선 · 알림음 · 끝남 표시 · 아이콘 범례 (2026-11-25 조정자, 결정 17)
- 끝남: 근거: docs/product/stock-team/additions.md R5-10 · C27 · E49 · E50 · N12 · V62 · T28(차수 표 1… — 커밋 4eb2b71(red) · 1d999c1(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 35차 업종표 · 금지 종목을 실제로 잇는다 — 시연에서 주문까지 간다 (2026-11-25 조정자, 34차 검토에서 발견)
- 끝남: 근거: 결정 19번(처음 목록: "P5 · P8 · P12의 자료 — 1차는 설정 파일의 금지 종목과 업종표"), 스펙 R7-3 · F5(규칙 화면), docs… — 커밋 49e6821(red) · 4000cd4(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 36차 하네스: 화면 린트 · 브라우저 e2e 특성 시험 (2026-11-26 조정자, 결정 23 — 사용자 "e2e랑 Lint 정적 툴들 붙여서 기계로 검사")
- 끝남: 동작을 바꾸지 않는 차수다(동작 잠금). 지금 구현에서 모든 시험이 통과해야 한다. — 커밋 dbc9971(red) · —(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 37차 `price-inha setup` 마법사와 `open` (2026-11-26 조정자, 결정 24 — 사용자 "cli로 다른 컴퓨터에서 설치하고 세팅까지 도와주는 것" · "CLI는 러스트로")
- 끝남: 근거: docs/research/onboarding-messenger.md 2.1 · 2.2 · 5장 (가) · (나), docs/research/install… — 커밋 7fd9c27(red) · 57a96a1(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 38차 CLI가 "도는 서버"의 신원을 확인한다 (2026-11-26 조정자, 37차 push 뒤 보안 검토 지적)
- 끝남: 근거: 37차 보안 검토 — price-inha setup(과 access-key · open)은 설정의 포트에서 답하는 것이 POST /api/session에… — 커밋 1761fb1(red) · af18722(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 39차 메신저(텔레그램)를 잇는다 — 등록 · 페어링 · 알림 · 명령 (2026-11-26 조정자, 결정 24 — 사용자 "텔레그램, 슬랙 등등 메신저도 등록 가능하게… 메신저를 연결해서 게이트를 둘 수도")
- 끝남: 근거: 결정 24, docs/research/onboarding-messenger.md 2.4~2.6 · 5장 (다) · (라), docs/dev/modules… — 커밋 630b58a(red) · e4e9cd3(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 40차 사람이 내리는 전체 정지 · 알림 전달처와 조용한 시간 (2026-11-26 조정자, 결정 25 · 24)
- 끝남: 근거: 결정 25(사람이 내리는 전체 정지 — store 20차의 TeamCause::OwnerStop), 결정 24(메신저 — 알림 종류별 전달처 · 조용한 … — 커밋 08e88d9(red) · b3f7f70(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 41차 메신저에서 팀 대화 · 전체 정지 알림 (2026-11-26 조정자, 결정 26 — 사용자 "메신저에서도 팀들끼리 대화 주고받는 것들 되긴 해야 해" · 40차 검토)
- 끝남: 근거: 결정 26 · 24, docs/research/onboarding-messenger.md 2.5(원본의 채널로 흐르는 대화 · 채널에서 온 글을 에이전트… — 커밋 ce253ee(red) · 43d82c9(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 42차 병렬로 만든 기능 다섯을 합쳐 잠근다 (2026-11-26 조정자, 결정 28 — 사용자 "전부 넣어" · "병렬로 돌려. 오케스트레이션이 그걸 합쳐")
- 끝남: 동작 잠금 차수다. 기능 다섯을 별도 작업 폴더에서 red(시험 커밋) → green(구현 커밋) → verify.sh server로 만들고, 조정자가 main… — 커밋 73b706d(red) · d3a2350(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 43차 병렬로 만든 기능 다섯(F~J)을 합쳐 잠근다 (2026-11-27 조정자, 결정 28 — 사용자 "이어서해" · "cli 구독으로 할거야… 윈도우 컴퓨터에서 cli를 설치해서 알아서 다 setup이 되게끔")
- 끝남: 동작 잠금 차수다. 42차와 같은 방식으로 기능 다섯을 별도 작업 폴더에서 red(시험 커밋) → green(구현 커밋)으로 만들고 조정자가 main에 합쳤다.… — 커밋 2ed06b0(red) · 79ae95b(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 44차 별도 작업 폴더의 기능 셋(K 모이기 · L 팀 지침 · M 경량화)을 합쳐 잠근다 (2026-11-27 조정자, 결정 29 · 30 · 31 · 28)
- 끝남: 동작 잠금 차수다. 기능 셋을 별도 작업 폴더에서 red → green으로 만들고 조정자가 main에 합쳤다. 이 차수는 합친 결과가 모든 시험을 통과하는지 보… — 커밋 4979ffe(red) · de94469(green) · 전문: `git show 1a73576:docs/dev/modules/server.md`

## 45차 백로그 다섯 묶음(P · Q · R · S · T)을 합쳐 잠근다 (2026-11-27 조정자, 결정 32 · 34 · 35 · 28 — 사용자 "백로그 다 실행해" · "남은 것들만 다 실행해 key 제외하고")
- 끝남: 동작 잠금 차수다. 백로그를 다섯 묶음으로 나눠 별도 작업 폴더에서 red → green으로 만들고 조정자가 main에 합쳤다(같은 날 store 22차 · a… — 커밋 193ee1d(red) · d0a540b(green) · 전문: `git show aa0b083:docs/dev/modules/server.md`

## 46차 체험판 · 남은 백로그 · 거래량 · 논의 끝 표시를 합쳐 잠근다 (2026-11-28 조정자, 결정 36 · 28 — 사용자 "실제로 동작하는 것처럼 데모버전으로 … 똑같이 실제버전이랑" · "다 처리해" · "푸쉬까지")
- 끝남: 동작 잠금 차수다. 별도 작업 폴더 넷에서 red → green으로 만들고 조정자가 main에 합쳤다(같은 날 market 9차 · store 23차 · bac… — 커밋 b5b3033(red) · 2f0721b(green) · 전문: `git show 68f78f0:docs/dev/modules/server.md`

## 47차 시연 모드의 키 등록은 어느 길로 띄워도 바깥에 닿지 않는다 (2026-11-28 조정자, 결정 36 · E56 — 사용자 "어긋난 것들 개선해")
- 끝남: 지금은 price-inha demo가 만든 체험 폴더(demo.json)에서만 키 확인을 가짜로 하고, run --demo로 띄운 서버에서는 키를 등록하면 실제… — 커밋 bffe0f6(red) · 68f78f0(green) · 전문: `git show 7b1c199:docs/dev/modules/server.md`

## 48차 시연에서 확인 없이 받은 키는 다음 실제 실행이 확인하기 전에는 쓰지 않는다 (2026-11-28 조정자, 보안 검토 5번 · 결정 36 · E56)
- 끝남: run --demo는 실제 보관 폴더를 그대로 쓴다. 그래서 시연 화면에서 넣은 키가 확인 없이 비밀 보관소에 저장되고, 다음 시연이 아닌 run이 그 키로 바… — 커밋 16cd8a2(red) · f1f2e90(green) · 전문: `git show 9df7fd9:docs/dev/modules/server.md`

## 49차 시연에서 받아 둔 키가 거절되면 공급자 키가 아닌 칸도 지운다 (2026-11-28 조정자, server 48차 남은 것 · 보안 검토 5)

48차는 거절된 키 가운데 공급자 키만 지우고(`remove_provider`), 증권사 · AI API 키 · 자료 칸(DART · ECOS · FRED) · 백업 토큰은 `pi-secrets`에 지우기 API가 없어 `held`(남긴 채 쓰지 않음)로 두었다. secrets 10차가 `SecretStore::remove(kind)` · `remove_slot(slot)`을 더했으므로 그 길을 쓴다.

1. 거절된 칸은 종류에 맞는 지우기(`remove` · `remove_slot` · `remove_provider`)로 지우고 `removed`. 안내는 "시연에서 받아 둔 ○○ 키가 확인되지 않아 지웠습니다 — 다시 등록하세요", 알림 한 번(48차와 같다).
2. `held`는 지우기가 실패한 경우(보관소 쓰기 실패 등)에만 남는다 — 그때도 쓰지 않고 "쓰지 않습니다 — 다시 등록하세요"로 안내한다.
3. 통과 · 확인 대기(`pending`) · 표시 파일 · doctor 줄 · 실제판 다시 등록의 동작은 48차 그대로다.

- 원본 동작 근거: 해당 없음(우리 것 — E56 · 결정 36 · 보안 검토 5번).
- 시험으로 확인할 것(`round73/`): 거절된 증권사 · AI API 키는 보관소에서 지우고(보관 폴더 어느 파일에도 값이 없다) `removed` · 지웠다는 안내 · 칸마다 알림 한 번 · 바깥 요청은 확인뿐 / 다시 켜도 지운 채로 안내하고 바깥에 묻지 않는다 / 지운 뒤 실제판에서 다시 등록하면 안내가 사라지고 등록된다.

### 대조

| 시험 · 문서 경로 | 판정 | 근거 |
|---|---|---|
| 새 시험 `round73/` | 유지 | 새로 쓴다(red 먼저, 3개 모두 실패 확인) — server 48차 남은 것 · 보안 검토 5 |
| `round72/main.rs` `바깥이_거절하면_키를_지우거나_쓰지_않고_안내하며_바깥_요청은_확인뿐이다`의 `broker["state"] == UNVERIFIED_HELD` 단언 | 고침 | 거절된 증권사 키도 이제 지우므로 `UNVERIFIED_REMOVED`로 바꾼다(그 한 줄만) — server 48차 남은 것 · 보안 검토 5 |
| 그 밖의 `round72/` 시험 · 그 밖의 server 시험 | 유지 | 통과 · 확인 대기 · 표시 파일 · doctor · 실제판 등록은 그대로다 (server 48차 남은 것 · 보안 검토 5) |

#### 잠금 (2026-11-28 조정자 — 별도 작업 폴더에서 red → green으로 만든 것을 합쳐 잠근다)

### 대조

| 시험 · 문서 경로 | 판정 | 근거 |
|---|---|---|
| 이번 차수의 새 시험과 위 대조 표의 고친 줄 | 유지 | 작업 폴더에서 red 커밋으로 먼저 쓰고 green 커밋으로 통과(server 48차 남은 것 · 보안 검토 5 · 보안 검토 MEDIUM secret-redaction-gap) |
| 그 밖의 server 시험 | 유지 | 동작이 바뀌지 않는다 |

## 50차 윈도에서 시험이 돈다 (2026-12-05 조정자, 윈도 실기 — 결정 37)

윈도 PC에서 server 시험이 컴파일되지 않는다(이 차수가 결정 37 예외의 끝이다 — 이 차수의 G2는 예외 없이 모든 모듈을 돈다).

1. `src/cli/proof.rs`의 시험 모듈과 시험(`round6/mod.rs` · `round7.rs` · `round8.rs` · `round16/binary.rs` · `round38/common.rs` · `round39/common.rs` · `round60/ledger.rs` · `round64/live.rs`(round68이 씀) · `round72/main.rs`)이 `std::os::unix`(권한 비트 등)를 쓰거나 Unix 전용 시험에서만 쓰는 import가 윈도에서 경고가 된다.
2. 브라우저 e2e 준비(`tests/e2e/support/demo-server.mjs`)가 실행 파일을 `target/debug/price-inha`로 찾는다. 윈도는 `price-inha.exe`다.
3. 컴파일이 된 뒤 윈도에서만 실패하는 시험이 더 나오면 같은 원칙으로 맞춘다(목록을 보고에 적는다).

- 원본 동작 근거: 원본에 없음(플랫폼 이식 — 같은 동작을 윈도에서도, 결정 37).
- 공통 원칙: 맥 · 리눅스 동작과 시험의 기대는 바꾸지 않는다. 시험은 윈도에서도 컴파일 · clippy(테스트, `-D warnings`) · 실행이 통과한다. Unix에만 있는 장치(권한 비트 · 프로세스 그룹 · 신호 · `/bin/sh`)를 보는 시험은, 윈도에도 같은 결과를 내는 동작이 있으면 윈도용 준비로 같은 기대를 보게 하고, 윈도에 그 동작이 없으면 `#[cfg(unix)]`로 두되 윈도에서 그 자리의 동작이 무엇인지 보고에 적는다. 윈도에서 같은 동작을 만들려면 새 바깥 의존이 필요하면 더하지 말고 멈춰 보고한다.
- 시험으로 확인할 것: 윈도 PC에서 이 모듈의 `cargo test` · clippy(테스트)가 통과하고, 맥 · 리눅스 시험 기대는 그대로다.
- 하지 않는 것: 다른 크레이트, 새 바깥 의존.

### 대조

윈도 PC(윈도 11)에서 `cargo build -p price-inha --tests --keep-going`과 컴파일되는 시험 대상 61개를 실제로 돌려 본 결과로 정했다. 컴파일이 안 되는 대상(lib 시험 · `server` · `round7` · `round8` · `round38` · `round39`)은 고친 뒤에야 실행 실패가 드러나므로 3번에 따라 그때 더 맞춘다.

| 시험 · 문서 경로 | 판정 | 근거 |
|---|---|---|
| `crates/server/src/cli/proof.rs::tests::증표_파일의_모양과_권한을_따진다` | 고침 | 지시서 50차 1번 — `home_with`가 `std::os::unix`(권한 비트)를 써서 lib 시험이 컴파일되지 않는다. 윈도의 구현(58차 `private_to_me`)은 권한을 보지 않으므로 권한 비트 기대(0o644 · 0o700 거절)는 `#[cfg(unix)]`, 모양 기대(64자 · 줄바꿈 거절)는 윈도에서도 본다. 맥 · 리눅스 기대는 그대로 |
| `crates/server/tests/round6/mod.rs`(`server` 대상) | 고침 | 지시서 50차 1번 — 맨 위 `use std::os::unix::fs::{MetadataExt, PermissionsExt}`로 대상 전체가 컴파일되지 않는다(`from_mode` · `mode` · `mtime` · `mtime_nsec`). 가짜 CLI는 `#!/bin/sh` 스크립트이고 작업 폴더 0700을 본다 — 윈도에 같은 동작이 없는 시험은 `#[cfg(unix)]`, 시각 비교(`옛_auth_json은_…`)처럼 std(`modified()`)로 같은 기대를 볼 수 있는 곳은 윈도용 준비로 맞춘다. 기대는 그대로 |
| `crates/server/tests/round7.rs` | 고침 | 지시서 50차 1번 — 맨 위 `PermissionsExt` import, 가짜 CLI(`#!/bin/sh` · `/bin/sleep` · `/bin/kill`)로 컴파일되지 않는다. 같은 원칙(가짜 CLI · 신호를 쓰는 시험은 `#[cfg(unix)]`, 나머지는 윈도에서도 돈다). 기대는 그대로 |
| `crates/server/tests/round8.rs` | 고침 | 지시서 50차 1번 — round7과 같은 까닭(맨 위 `PermissionsExt`, `/bin/sh` 가짜 CLI · `/bin/kill`). 기대는 그대로 |
| `crates/server/tests/round38/common.rs` | 고침 | 지시서 50차 1번 — `FakeCli::new`의 `PermissionsExt` · `#!/bin/sh` 스크립트로 `round38` 대상이 컴파일되지 않는다. 가짜 CLI를 쓰는 시험(`ai` · `flow` · `guard` · `keys` · `noserver` · `open` · `run`)은 윈도에 같은 동작이 없으면 `#[cfg(unix)]`, 아니면 윈도용 준비. 기대는 그대로 |
| `crates/server/tests/round39/common.rs` | 고침 | 지시서 50차 1번 — `make_home` · `read_proof` · `write_proof`의 권한 비트로 `round39` 대상이 컴파일되지 않는다. 윈도는 보관 폴더 · 증표의 권한을 보지 않으므로(58차) 권한 비트를 쓰는 기대는 `#[cfg(unix)]`, 증표 내용 기대는 윈도에서도 본다 |
| `crates/server/tests/round16/binary.rs` | 고침 | 지시서 50차 1번 — `files_under` import가 `#[cfg(unix)]` 시험에서만 쓰여 윈도 clippy(`-D warnings`)에서 경고 |
| `crates/server/tests/round16/binary.rs::log_file을_주면_기록이_그_파일에_생긴다` | 고침 | 지시서 50차 3번 — 윈도 실행 실패("주소를 열지 못했습니다: uncategorized error"). `env_clear()`가 윈도 소켓에 필요한 `SystemRoot`까지 지운다. 윈도 준비만 그 환경을 넘긴다. 기대는 그대로 |
| `crates/server/tests/round16/service.rs::linux_정의의_칸과_dry_run의_명령_순서` | 고침 | 지시서 50차 3번 — 윈도 실행 실패. 윈도 임시 경로의 `\`를 구현이 systemd 인용 규칙대로 `"C:\\…"`로 적는데 기대는 날 경로다. 윈도 준비(또는 윈도에서 기대 문자열을 인용 규칙으로 만든다)만 고친다. 맥 · 리눅스 기대는 그대로 |
| `crates/server/tests/round60/ledger.rs` | 고침 | 지시서 50차 1번 — `TEAM_GUIDELINES_FILE` import가 `#[cfg(unix)]` 블록에서만 쓰여 윈도 경고 |
| `crates/server/tests/round72/main.rs` | 고침 | 지시서 50차 1번 — 변수 `path`가 `#[cfg(unix)]` 블록에서만 쓰여 윈도 경고 |
| `crates/server/tests/round64/live.rs`(round68이 씀) | 유지 | 윈도에서 컴파일 · clippy(테스트) 경고 없음, `round68` 8개 통과. 고칠 것이 드러나지 않았다 |
| `crates/server/tests/round22/ai_cap.rs::설정에_하루_ai_호출_상한을_적으면_그_값이_쓰이고_비우면_상한이_없다` | 고침 | 지시서 50차 3번 — 윈도 실행 실패(`InvalidValue { name: "--home" }`). 드라이브 없는 `/…` 경로는 윈도에서 절대 경로가 아니다. 윈도 준비는 드라이브 있는 절대 경로를 준다. 기대는 그대로 |
| `crates/server/tests/round22/ai_cap.rs::하루_ai_호출_상한이_정수가_아니거나_0이면_받지_않는다` | 고침 | 지시서 50차 3번 — 위와 같은 까닭 |
| `crates/server/tests/round67/place.rs`(4개: `home을_주면_…` · `보관_폴더를_주지_않으면_…` · `직접_준_포트는_…` · `환경_변수의_보관_폴더도_…`) | 고침 | 지시서 50차 3번 — 윈도 실행 실패(`HomeNotFound` · `InvalidValue`). `/u` · `/srv/pi` 같은 드라이브 없는 경로가 윈도에서 절대 경로가 아니다. 윈도 준비는 드라이브 있는 경로로, 기대(`-demo` 붙임 · 그대로 씀)는 그대로 |
| `crates/server/tests/round67/pace.rs`(2개) · `crates/server/tests/round67/plan.rs`(2개) | 고침 | 지시서 50차 3번 — 위와 같은 까닭(`Some(Path::new("/u"))` → `HomeNotFound`) |
| `crates/server/tests/round40/wizard.rs::setup_messenger는_토큰에서_코드를_거쳐_연결까지_가고_출력에_토큰이_없다` | 고침 | 지시서 50차 3번 — 윈도 실행 실패("도는 서버가 없습니다"). `Wizard::spawn`의 `env_clear()`가 `SystemRoot`를 지워 자식이 떠 있는 서버에 닿지 못한다(`PATH`도 `/usr/bin:/bin`). 윈도 준비만 고친다. 기대는 그대로 |
| `crates/server/tests/round40/wizard.rs::setup_messenger에서_빈_토큰_줄이면_건너뛰고_아무것도_부르지_않는다` | 고침 | 지시서 50차 3번 — 위와 같은 까닭 |
| `crates/server/tests/round58/setup_ai.rs::claude가_없으면_설치와_로그인을_안내하고_엔터_뒤에_다시_찾는다` | 고침 | 지시서 50차 3번 — 윈도 실행 실패. 가짜 `claude`가 `#!/bin/sh` 스크립트라 윈도에서 찾거나 돌 수 없다(`env_clear()`로 `SystemRoot`도 없음). 윈도에 같은 가짜가 없으면 `#[cfg(unix)]`로 두고 윈도 동작을 보고에 적는다 |
| `crates/server/tests/round58/setup_ai.rs::안내_뒤에_설치하고_엔터를_누르면_찾아서_빈_줄이_cli를_고른다` | 고침 | 지시서 50차 3번 — 위와 같은 까닭 |
| `crates/server/tests/round18/wake.rs::새_공시와_새_뉴스가_뉴스_공시_시세_담당을_깨우고_다시_켜도_같은_것으로_두_번_깨우지_않는다` | 열어 둠 | 윈도 전체 실행에서만 실패하고 혼자 돌리면 통과한다. 윈도 탓(닫힌 로컬 포트 연결 거절이 약 2초)인지 부하 탓인지 가리지 못했다 — N1이 전체 실행에서 다시 보고 윈도 탓이면 3번으로 준비를 고친다 |
| `crates/server/tests/e2e/support/demo-server.mjs` | 고침 | 지시서 50차 2번 — 실행 파일을 `target/debug/price-inha`로 찾는다. 윈도(`process.platform === "win32"`)는 `price-inha.exe`. 맥 · 리눅스는 그대로 |
| 이미 `#[cfg(unix)]`로 나뉜 시험(`round11/phone.rs` · `round16/common.rs` · `round16/doctor.rs` · `round17/carry.rs` · `round19/main.rs`의 `memory` · `round61/archive.rs` · `round65/log_file.rs`) | 유지 | 윈도에서 컴파일 · 실행이 통과한다. 윈도의 그 자리 동작은 권한 비트를 걸지도 보지도 않는 것(58차) |
| 그 밖의 server 시험(윈도에서 통과한 나머지 대상 · `tests/web/` 화면 시험) | 유지 | 이번 차수와 무관 — 윈도에서 그대로 통과하거나 플랫폼 장치를 쓰지 않는다 |
| `docs/dev/modules/server.md` 앞 차수의 권한 규칙(0600 · 0700) · 58차 윈도 규칙 | 유지 | 결정 37 — 맥 · 리눅스 동작과 기대는 바꾸지 않는다 |

### 대조

(동작 잠금으로 다시 엶) 첫 N1이 준비만 고치자 윈도에서 server 시험이 모두 통과해 red가 성립하지 않았다(src를 바꾸지 않는 이식 차수). 그래서 이 차수를 동작 잠금 모드(`reopen --lock`, G1은 "지금 구현에서 모두 통과")로 다시 열었다. 위 표는 그대로 따르고, 컴파일이 된 뒤 드러난 줄(50차 3번)을 더한다.

| 시험 · 문서 경로 | 판정 | 근거 |
|---|---|---|
| 위 `### 대조` 표의 모든 줄 | 유지 | 판정 그대로 — 모드만 동작 잠금으로 바뀐다 |
| `crates/server/src/settings.rs` 시험 모듈 · `tests/server.rs` · `tests/round4/mod.rs` · `tests/setup/mod.rs`의 드라이브 없는 `/h` · `/tmp/pi-home` · `/srv/pi` · `/home/tester` | 고침 | 50차 3번 — 윈도에서 절대 경로가 아니다. OS마다 나뉜 상수로(unix 값은 그대로) |
| `crates/server/tests/round39/common.rs`의 `Broken::Wide`(0644 증표)와 그것을 쓰는 impostor 시험 | 고침 | 50차 3번 · 58차 — 윈도에는 권한 비트가 없고 증표 권한을 보지 않는다. `Wide`만 `#[cfg(unix)]`, Missing · Other는 윈도에서도 본다 |
| `crates/server/tests/server.rs::증권사에_연결되지_않으면_닿지_않는다고_알린다` | 고침 | 50차 3번 — 윈도의 닫힌 루프백 포트 연결 거절이 약 2초 걸린다. 윈도에서만 지켜보는 시간을 늘린다(기대는 같다) |
| `crates/server/tests/round18/wake.rs::새_공시와_새_뉴스가_…_두_번_깨우지_않는다` (위 표의 열어 둠) | 유지 | 전체 실행 두 번 모두 통과 — 재현되지 않아 준비를 고치지 않는다 |
