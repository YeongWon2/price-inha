# AI 하네스 점검 개선 진행

> 전체 13개 중 13개 완료. 남은 일이 없어요.

## 남은 일

위에서부터 해요. 먼저 할 일이 생기면 위에 끼우고, 있던 일은 아래로 밀려요.

## 완료

- [x] 1-1 메시지 요청 본문의 맨 위에 `cache_control: {"type": "ephemeral"}`이 담겨요. (ai)
  - 검사: `crates/ai/tests/harness_audit.rs`
- [x] 1-2 사용량 기록 자리를 끼우면 호출마다 모델 · 토큰(캐시 쓰기 · 읽기 포함) · 멈춘 이유를 넘겨요. (ai)
  - 검사: `crates/ai/tests/harness_audit.rs`
- [x] 1-3 thinking 모델이면 adaptive thinking과 `drop_block` 묶음 설정 · 그 beta 헤더를 보내요. (ai)
  - 검사: `crates/ai/tests/harness_audit.rs`
- [x] 1-4 thinking을 받지 않는 모델(`claude-haiku-4-5` 등)이면 `thinking`을 보내지 않아요. (ai)
  - 검사: `crates/ai/tests/harness_audit.rs`
- [x] 1-5 앞선 응답과 글이 같은 assistant 메시지는 그 응답의 내용 블록을 그대로 되돌려 보내요. (ai)
  - 검사: `crates/ai/tests/harness_audit.rs`
- [x] 1-6 effort를 정하면 thinking 모델에 `output_config.effort`로 보내고, 안 정하면 보내지 않아요. (ai)
  - 검사: `crates/ai/tests/harness_audit.rs`
- [x] 1-7 대체 모델을 받는 모델이면 `fallbacks: "default"`와 그 beta 헤더를 보내요. (ai)
  - 검사: `crates/ai/tests/harness_audit.rs`
- [x] 1-8 대체 모델을 받지 않는 모델(`claude-haiku-5-5` 등)이면 `fallbacks`를 보내지 않아요. (ai)
  - 검사: `crates/ai/tests/harness_audit.rs`
- [x] 2-1 공급자가 `refusal`로 멈추면 다시 묻지 않고 응답 실패(`Refused`)로 끝나요. (agent)
  - 검사: `crates/agent/tests/harness.rs`
- [x] 2-2 공급자가 `max_tokens`로 멈추면 잘린 글을 저장하지 않고 응답 실패(`Truncated`)로 끝나요. (agent)
  - 검사: `crates/agent/tests/harness.rs`
- [x] 2-3 도구 포트가 사용법(`Tools::guide`)을 주면 시스템 글에 그 사용법이 담겨요. (agent)
  - 검사: `crates/agent/tests/harness.rs`
- [x] 3-1 담당 시스템 글에 `knowledge_search` 인자 모양과 `report_problem` 도구가 담겨요. (server)
  - 검사: `crates/server/tests/round74/main.rs`
- [x] 3-2 담당이 `report_problem`을 부르면 도구 결과로 매번 같은 고정 확인 글을 받아요. (server)
  - 검사: `crates/server/tests/round74/main.rs`

## 확인요청에 남길 것

## 약속과 결정

- 2026-12-06 effort 값은 정하지 않음 — 측정 전에는 모델별 API 기본값, with_effort 자리만 둠
- 2026-12-06 max_tokens 4096 · 반복 상한 20 · 시간 제한은 그대로 — Truncated 수와 사용량 기록으로 잰 뒤 정함
- 2026-12-06 사용량과 고장 신고(report_problem)는 서버 기록(tracing)에 남김
- 2026-12-06 thinking 블록 되돌리기는 API 키 연결에서만(CLI 경로는 블록을 받지 못함)
- 2026-12-06 (사용자 동의) 잠근 뒤 fmt로 바뀐 시험과 #[allow]를 쓴 시험 3개는 모양만 고쳐 작업을 닫는 길로 잠금을 내림 — 검사 내용은 그대로
