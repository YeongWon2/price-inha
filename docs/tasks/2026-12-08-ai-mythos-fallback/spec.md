# Mythos 5.2도 거절 대체 모델 쓰기

> 담당 모델을 Claude Mythos 5.2로 고른 사람도 거절(refusal)을 받으면 서버가 대체 모델로 다시 답하게 돼요.

## 요구사항

- `claude-mythos-5-2` 요청에도 서버 쪽 대체 모델 설정이 붙어야 해요.

## 작업내용

### ai

- `claude-mythos-5-2` 요청 본문에 `fallbacks: "default"`와 그 beta 머리말이 있어요.

## 원본 동작 근거

- 원본에 없음 — Claude API 공식 가이드(claude-api 스킬 2026-11-03판): Mythos 5.2는 Fable 5.2와 API 모양이 같고, 거절 대체를 기본으로 켜요.

## AI가 정한 것

- Mythos 5.1은 가이드가 대체를 켜라고 적지 않아 넣지 않아요(받지 않는 칸을 보내 400을 받지 않게).

## 기술 참고

- `crates/ai/src/caps.rs`의 서버 쪽 대체 모델 목록에 `claude-mythos-5-2`를 더해요.
