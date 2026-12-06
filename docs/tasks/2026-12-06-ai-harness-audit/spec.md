# AI 하네스 점검 개선

> 담당 AI가 거절 · 잘린 답을 정상 답으로 착각하지 않고, 도구 쓰는 법을 알고, 캐시와 사용량 기록으로 비용을 잴 수 있게 돼요.

## 요구사항

- 2026-12-06 하네스 점검(대상 `claude-sonnet-5-5`)의 지적을 고쳐야 해요.
- 기존 잠긴 시험은 고치지 않고 그대로 통과해야 해요.
- 고른 모델이 받지 못하는 칸은 보내지 않아야 해요.

## 작업내용

### ai

- 메시지 요청 본문의 맨 위에 `cache_control: {"type": "ephemeral"}`이 담겨요.
- 사용량 기록 자리를 끼우면 호출마다 모델 · 토큰(캐시 쓰기 · 읽기 포함) · 멈춘 이유를 넘겨요.
- thinking 모델이면 adaptive thinking과 `drop_block` 묶음 설정 · 그 beta 헤더를 보내요.
- thinking을 받지 않는 모델(`claude-haiku-4-5` 등)이면 `thinking`을 보내지 않아요.
- 앞선 응답과 글이 같은 assistant 메시지는 그 응답의 내용 블록을 그대로 되돌려 보내요.
- effort를 정하면 thinking 모델에 `output_config.effort`로 보내고, 안 정하면 보내지 않아요.
- 대체 모델을 받는 모델이면 `fallbacks: "default"`와 그 beta 헤더를 보내요.
- 대체 모델을 받지 않는 모델(`claude-haiku-5-5` 등)이면 `fallbacks`를 보내지 않아요.

### agent

- 공급자가 `refusal`로 멈추면 다시 묻지 않고 응답 실패(`Refused`)로 끝나요.
- 공급자가 `max_tokens`로 멈추면 잘린 글을 저장하지 않고 응답 실패(`Truncated`)로 끝나요.
- 도구 포트가 사용법(`Tools::guide`)을 주면 시스템 글에 그 사용법이 담겨요.

### server

- 담당 시스템 글에 `knowledge_search` 인자 모양과 `report_problem` 도구가 담겨요.
- 담당이 `report_problem`을 부르면 도구 결과로 매번 같은 고정 확인 글을 받아요.

## 원본 동작 근거

- 캐시 · 사용량 기록 · thinking 되돌리기 · effort · 서버 쪽 대체 모델 · 거절과 잘림 구분 · 도구 사용법 · 고장 신고 도구 — 원본에 없음(Claude API 공식 문서와 하네스 점검을 따름).
- 빈 답이면 같은 요청을 다시 보내는 것과 오류 상한(3번)은 원본(Hermes) 그대로 둬요.

## AI가 정한 것

- effort 값은 정하지 않아요: 측정 전에는 각 모델의 API 기본값을 쓰고(`with_effort`로 고를 수 있는 자리만 만듦), 값은 실제 논의로 잰 뒤 정해요.
- `max_tokens`(4096) · 반복 상한(20) · 시간 제한(장중 60/180초)은 바꾸지 않아요. 이번 일로 잘린 답이 `Truncated`로 따로 세지고 사용량이 기록되니, 그것으로 잰 뒤 정해요.
- 글 안 JSON 도구 호출(결정 12)과 담당 6명 구조는 사용자 결정 · 기획이라 바꾸지 않아요.
- 사용량과 고장 신고는 서버 기록(`tracing`)에 남겨요 — 운영자가 이미 읽는 곳이에요.
- thinking 되돌리기는 API 키 연결에서만 해요(CLI는 한 번씩 부르는 구독 경로라 블록을 받지 못함).

## 기술 참고

- 잠긴 시험이 `Usage` · `CompletionResponse` · `Message`를 직접 만드니 칸을 늘리지 않고 공급자에 자리를 둬요.
- 최근 응답의 내용 블록은 공급자 안에 최대 64개 기억하고, 사용량은 `UsageSink` trait로 넘겨요.
- 모델 이름 표로 고르고(thinking: Opus 4.6+ · Sonnet 4.6+ · Haiku 5 · Fable · Mythos), beta는 쉼표로 이어요.
