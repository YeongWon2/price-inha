// 서버 응답 형(결정 42): 서버 Rust 구조체에서 만든 파일이라 손으로 고치지 않는다.
// 다시 만들기: PI_WRITE_WEB_TYPES=1 cargo test -p price-inha --test round83 화면_형

export type Trend = "up" | "down" | "flat";

export type CashLine = {
/**
 * 통화 글자(`KRW` · `USD`).
 */
currency: string,
/**
 * 쓸 수 있는 돈.
 */
available: string,
/**
 * 주문에 묶인 돈.
 */
held: string,
/**
 * 결제 전 돈.
 */
unsettled: string, };

export type HoldingLine = {
/**
 * 종목 코드.
 */
symbol: string,
/**
 * 시장(`kr` · `us`).
 */
market: string,
/**
 * 통화 글자.
 */
currency: string,
/**
 * 수량.
 */
quantity: string,
/**
 * 평균 단가.
 */
average_price: string,
/**
 * 지금 값(받은 시세).
 */
last_price: string | null,
/**
 * 평가 = 수량 × 지금 값.
 */
value: string | null,
/**
 * 평가 손익 = 평가 − 수량 × 평균 단가.
 */
pnl: string | null,
/**
 * 평가 손익의 오름내림.
 */
trend: Trend | null, };

export type EquityLine = {
/**
 * 통화 글자.
 */
currency: string,
/**
 * 평가액.
 */
total: string,
/**
 * 그날 시작 평가액.
 */
day_start: string,
/**
 * 오늘 손익 = 평가액 − 그날 시작.
 */
day_pnl: string,
/**
 * 오늘 손익의 오름내림.
 */
day_trend: Trend,
/**
 * 최고 평가액.
 */
peak: string,
/**
 * 낙폭 %(판정과 같은 셈, 소수 둘째 자리).
 */
drawdown_pct: string,
/**
 * 낙폭 한도 %.
 */
drawdown_limit_pct: string | null,
/**
 * 낙폭 막대 비율 = 낙폭 ÷ 한도(0~1, [`drawdown_ratio`]).
 */
drawdown_ratio: string | null, };

export type AccountReply = {
/**
 * 늘 `paper`(모의계좌).
 */
account: "paper",
/**
 * 통화마다 현금.
 */
cash: Array<CashLine>,
/**
 * 보유 종목(수량 0은 빼요).
 */
holdings: Array<HoldingLine>,
/**
 * 통화마다 평가액.
 */
equity: Array<EquityLine>, };

export type TemplateState = "simulating" | "promotion_pending" | "live" | "stopped";

export type StyleName = "day_trade" | "swing" | "long_term";

export type CriterionName = "trades" | "trading_days" | "net_pnl" | "max_drawdown" | "out_of_sample";

export type TemplateField = {
/**
 * 칸 이름(안정된 영문 키).
 */
key: string,
/**
 * 지금 값.
 */
value: unknown,
/**
 * 절대 상한(퍼센트 십진수 글자). 상한이 없으면 없음.
 */
cap: string | null,
/**
 * 지금 상태에서 값을 넣을 수 있는가(잠김의 반대).
 */
editable: boolean,
/**
 * 이 화면의 값 맞추기 경로가 이 칸을 받는가.
 */
adjustable: boolean, };

export type TemplateChange = {
/**
 * 칸 이름.
 */
key: string,
/**
 * 앞 값.
 */
before: unknown,
/**
 * 뒤 값.
 */
after: unknown,
/**
 * 넓힘인가.
 */
widened: boolean, };

export type TemplateRevision = {
/**
 * 판 번호.
 */
revision: number,
/**
 * 쓴 시각(유닉스 밀리초).
 */
at: number,
/**
 * 앞 판과의 바뀐 칸(첫 판은 빈 목록).
 */
changes: Array<TemplateChange>,
/**
 * 사용자 변경 개선안 번호.
 */
proposal: number | null, };

export type PromotionLine = {
/**
 * 기준.
 */
criterion: CriterionName,
/**
 * 필요한 값(십진수 글자).
 */
need: string,
/**
 * 지금 값(십진수 글자). 아직 없으면 없음.
 */
have: string | null,
/**
 * 채웠는가.
 */
met: boolean, };

export type TemplateEntry = {
/**
 * 템플릿 번호.
 */
id: number,
/**
 * 스타일. 값을 읽지 못하면 없음.
 */
style: StyleName | null,
/**
 * 상태.
 */
state: TemplateState,
/**
 * 지금 판 번호.
 */
revision: number,
/**
 * 칸 목록(`template_view` 순서).
 */
fields: Array<TemplateField>,
/**
 * 판 이력.
 */
revisions: Array<TemplateRevision>,
/**
 * 승격 기준 줄.
 */
promotion: Array<PromotionLine>,
/**
 * 승격대기일 때 기다리는 실전 승격 승인 번호.
 */
approval: string | null,
/**
 * "실전 운용 시작"을 누를 수 있는가: 승격대기이고 승인 번호가 있을 때만.
 */
can_promote: boolean,
/**
 * "멈추기"를 띄우는가: 실전중일 때만.
 */
can_stop: boolean, };

export type TemplatesReply = {
/**
 * 쓰는 템플릿 번호(가장 늦게 만든 것). 없으면 없음.
 */
current: number | null,
/**
 * 모든 템플릿(번호 차례).
 */
templates: Array<TemplateEntry>, };

export type TeamStateName = "operating" | "resting" | "daily_limit_halt" | "anomaly_halt" | "full_stop";

export type DayPlanName = "trade" | "rest";

export type StopCauseName = "owner_stop" | "max_loss";

export type TeamReply = {
/**
 * 팀 상태.
 */
state: TeamStateName,
/**
 * 오늘 정한 할 일(정한 것이 없으면 없음).
 */
plan: DayPlanName | null,
/**
 * 오늘 쉬는 이유.
 */
reason: string | null,
/**
 * 사는 주문이 나가지 않는 까닭 안내.
 */
notice: string | null,
/**
 * 전체 정지의 사유.
 */
stop_cause: StopCauseName | null,
/**
 * "전체 정지"를 누를 수 있는가.
 */
can_stop: boolean,
/**
 * "다시 시작"을 누를 수 있는가.
 */
can_restart: boolean, };

export type TeamActionReply = {
/**
 * 바뀐 팀 상태.
 */
state: TeamStateName,
/**
 * 사는 주문이 나가지 않는 까닭 안내(없으면 없음).
 */
notice: string | null, };

export type TeamRefusalCode = "keys_required" | "not_stopped" | "already_stopped";

export type TeamRefusal = {
/**
 * 거절 까닭 글자.
 */
error: TeamRefusalCode,
/**
 * 화면에 보일 안내 글.
 */
message: string, };

export type TemplateSaved = {
/**
 * 템플릿 번호.
 */
id: number,
/**
 * 새 판 번호.
 */
revision: number,
/**
 * 바뀐 뒤 상태.
 */
state: TemplateState, };

export type TemplateNeedsApproval = {
/**
 * 늘 `"needs_approval"`.
 */
state: "needs_approval",
/**
 * 사용자 변경 개선안 번호.
 */
proposal: number,
/**
 * 위험을 키운 칸의 받는 이름들.
 */
widened: Array<string>,
/**
 * 승인 요청 번호.
 */
number: string, };

export type TemplateSaveRefusalCode = "invalid_input" | "not_found" | "locked" | "over_cap";

export type TemplateSaveRefusal = {
/**
 * 거절 까닭 글자.
 */
error: TemplateSaveRefusalCode,
/**
 * 화면에 보일 안내 글.
 */
message: string,
/**
 * 상한을 어긴 칸의 받는 이름들(상한 넘음에만 실린다).
 */
fields?: Array<string>, };

export type TradeState = "discussing" | "judged" | "awaiting_approval" | "blocked" | "ordered" | "holding" | "sold" | "reviewed";

export type TradeAccount = "paper" | "live";

export type DiscussionEnd = {
/**
 * 까닭 코드(지켜보기는 실행기가, 오류는 서버가 남긴 것).
 */
reason_code: string,
/**
 * 서버가 정한 쉬운 말 까닭 글. 모르는 까닭 코드면 없음.
 */
reason_text: string | null,
/**
 * 끝 줄의 시각(유닉스 밀리초).
 */
at: number, };

export type TradeItem = {
/**
 * 매매 번호.
 */
id: number,
/**
 * 종목 코드.
 */
symbol: string,
/**
 * 계좌 종류.
 */
account: TradeAccount,
/**
 * 지금 상태.
 */
state: TradeState,
/**
 * 만든 시각.
 */
created_at: number,
/**
 * 마지막으로 바뀐 시각.
 */
updated_at: number,
/**
 * 판단한 시각. 판단 전이면 없음.
 */
decided_at: number | null,
/**
 * (69차) 논의중인데 마지막 논의가 지켜보기로 끝났으면 그 끝.
 */
watched?: DiscussionEnd,
/**
 * (69차) 논의중인데 마지막 논의가 오류로 끝났으면 그 끝.
 */
failed?: DiscussionEnd, };

export type TradesReply = {
/**
 * 줄들(최근 것부터).
 */
trades: Array<TradeItem>,
/**
 * 다음 쪽의 `before` 값.
 */
next: number | null, };

export type ApprovalStatus = "pending" | "approved" | "rejected" | "no_answer" | "expired";

export type ApprovalItem = {
/**
 * 승인 요청 번호.
 */
id: number,
/**
 * 승인 번호 글.
 */
number: string,
/**
 * 가린 사유 글.
 */
summary: string,
/**
 * 결과.
 */
status: ApprovalStatus,
/**
 * 요청한 시각.
 */
created_at: number,
/**
 * 답한 시각. 답 전이면 없음.
 */
resolved_at: number | null,
/**
 * 승인을 쓴 시각. 쓰기 전이면 없음.
 */
consumed_at: number | null, };

export type ApprovalsReply = {
/**
 * 줄들(최근 것부터).
 */
approvals: Array<ApprovalItem>,
/**
 * 다음 쪽의 `before` 값.
 */
next: number | null, };

export type Direction = "bull" | "bear" | "neutral";

export type Confidence = "low" | "mid" | "high";

export type Decision = "buy" | "sell" | "watch";

export type OpinionLine = {
/**
 * 담당 id.
 */
agent: string,
/**
 * 담당 이름(모르는 담당이면 id).
 */
name: string,
/**
 * 담당 점수, 없으면 null.
 */
score: number | null,
/**
 * 방향, 기권이면 null.
 */
direction: Direction | null,
/**
 * 확신도, 기권이면 null.
 */
confidence: Confidence | null,
/**
 * 한 줄 이유(가린 글).
 */
reason: string,
/**
 * 보는 기간(거래일 수), 모르면 null.
 */
horizon_days: number | null,
/**
 * 기권했는가.
 */
abstained: boolean,
/**
 * "강세" · "약세" · "중립" · "기권".
 */
direction_text: string,
/**
 * "높음" · "보통" · "낮음", 기권이거나 없으면 "없음".
 */
confidence_text: string,
/**
 * 확신도 막대 칸 수(0~3).
 */
confidence_level: number,
/**
 * "보는 기간 20거래일", 없으면 "보는 기간 없음".
 */
horizon_text: string,
/**
 * 한 줄 이유 글, 비었으면 "없음".
 */
reason_text: string, };

export type LeaderLine = {
/**
 * 매매 계획의 방향, 없으면 지켜보기.
 */
decision: Decision,
/**
 * "사기" · "팔기" · "지켜보기".
 */
decision_text: string,
/**
 * 팀장 요약(가린 글).
 */
summary: string,
/**
 * 뒤집힐 조건(가린 글).
 */
flip_condition: string, };

export type VoteCount = { bull: number, bear: number, neutral: number, abstain: number, };

export type BasisCardFields = {
/**
 * 담당 줄(팀 차례).
 */
opinions: Array<OpinionLine>,
/**
 * 팀장 칸, 기록이 없으면 null.
 */
leader: LeaderLine | null,
/**
 * 찬반 수.
 */
votes: VoteCount,
/**
 * "강세 n · 약세 n · 중립 n · 기권 n".
 */
votes_text: string,
/**
 * 자료 이름을 " · "로 이은 글(겹친 이름은 한 번), 없으면 "없음".
 */
sources_text: string, };

export type PushKey = {
/**
 * VAPID 공개키.
 */
key: string, };

export type NoticeLine = {
/**
 * 알림 차례 번호(`after=`에 넘긴다).
 */
seq: number,
/**
 * 알림 종류 이름.
 */
kind: string, title: string, body: string,
/**
 * 만든 시각(밀리초). 모르면 없음.
 */
at: number | null,
/**
 * 누르면 열 주소.
 */
link?: string, };

export type ClampLine = {
/**
 * 한도의 영문 키.
 */
limit: string,
/**
 * 줄이기 전 수량.
 */
before: string,
/**
 * 줄인 뒤 수량.
 */
after: string,
/**
 * 사람이 읽는 사유(모르는 키면 키 그대로).
 */
reason: string,
/**
 * 화면에 보일 글("12주 → 9주(종목 비중 한도)").
 */
text: string, };

export type ApprovalExtras = {
/**
 * 담당 투표 수.
 */
votes?: VoteCount,
/**
 * 투표 글("강세 n · 약세 n · 중립 n · 기권 n").
 */
votes_text?: string,
/**
 * 한도 적용 줄들(적용한 순서).
 */
clamps?: Array<ClampLine>, };

export type ApprovalCard = { number: string,
/**
 * 요청 사유(비밀 값은 가린 글).
 */
summary: string,
/**
 * 승인 지문(보낼 때 그대로 돌려준다).
 */
fingerprint: string,
/**
 * 확인 칸에 보일 짧은 코드(지문 앞 6자).
 */
short_code: string,
/**
 * 상태 이름.
 */
status: string,
/**
 * 담당 투표 수.
 */
votes?: VoteCount,
/**
 * 투표 글("강세 n · 약세 n · 중립 n · 기권 n").
 */
votes_text?: string,
/**
 * 한도 적용 줄들(적용한 순서).
 */
clamps?: Array<ClampLine>, };

export type DecideReply = {
/**
 * `"approved"` · `"rejected"`.
 */
result: string,
/**
 * 거절됐으면 그 까닭(승인됐으면 없음).
 */
reason: string | null, };

export type ChatResponse = {
/**
 * 서버가 붙인 응답 번호.
 */
requestId: string,
/**
 * 화면이 만든 사용자 글 번호.
 */
sourceMessageId: string,
/**
 * 답하는 담당 id.
 */
agent: string,
/**
 * `"team"` · `"direct"`.
 */
room: string,
/**
 * 단계(`queued` · `thinking` · `complete` · `failed` 등).
 */
status: string,
/**
 * 답 본문(끝나기 전에는 빈 글).
 */
content: string,
/**
 * 마지막으로 바뀐 시각(밀리초).
 */
updatedAt: number,
/**
 * 실패 까닭(실패했을 때만).
 */
error: string | null, };

export type OfficeAgentLine = { agent: string,
/**
 * 자리 이름(`bed` · `desk` · `meeting`).
 */
place: string,
/**
 * 일 이름(`idle` · `queued` · `thinking` · `failed`).
 */
work: string,
/**
 * (33차 4번) 부르기 단계.
 */
phase: string,
/**
 * 부른 까닭(부르지 않았으면 없음).
 */
reason: string | null, };

export type OfficePendingApproval = {
/**
 * ✋를 띄울 담당 id.
 */
agent: string, number: string,
/**
 * 요청을 만든 시각(밀리초).
 */
created_at: number,
/**
 * 비밀 값을 가린 요약.
 */
summary: string,
/**
 * 지문 앞 6자.
 */
short_code: string, };

export type OfficeSnapshot = { agents: Array<OfficeAgentLine>,
/**
 * 끝나지 않은 응답들.
 */
pending: Array<ChatResponse>,
/**
 * 스냅샷 직전의 마지막 이벤트 번호(그 뒤는 `/ws?last_seq=`로 받는다).
 */
last_seq: number,
/**
 * (22차 1번) 최근 팀 대화(`last_seq`까지, 번호가 붙은 줄).
 */
talk: Array<unknown>,
/**
 * (34차 1번) 아직 기다리는 승인 요청(오래된 것부터).
 */
pending_approvals: Array<OfficePendingApproval>,
/**
 * (51차, C21) 지금 도는 논의의 진행 단계(없으면 null).
 */
progress: unknown, };

export type OfficeApproval = { number: string,
/**
 * 비밀 값을 가린 요약.
 */
summary: string,
/**
 * 지문 앞 6자.
 */
short_code: string,
/**
 * 상태 이름.
 */
status: string,
/**
 * (34차 1번, C27) ✋를 띄울 담당 id.
 */
agent: string,
/**
 * `waiting` · `answered` · `expired`.
 */
state: string,
/**
 * 담당 투표 수.
 */
votes?: VoteCount,
/**
 * 투표 글("강세 n · 약세 n · 중립 n · 기권 n").
 */
votes_text?: string,
/**
 * 한도 적용 줄들(적용한 순서).
 */
clamps?: Array<ClampLine>, };
