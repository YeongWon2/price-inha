# docs 정리 마무리

> 문서가 `docs/domain` · `docs/tasks` 둘뿐이어도 코드 주석 · 지도 · 설치 안내가 모두 새 자리를 가리키게 돼요.

## 요구사항

- 지워진 문서 폴더(`docs/dev` · `product` · `research` · `images`)를 안 가리켜야 해요.
- `crates/*/tests`(잠긴 시험)는 고치지 않아야 해요.

## 작업내용

### server

- `crates/*/src`의 어느 줄도 지워진 문서 폴더를 가리키지 않아요.

## 원본 동작 근거

- 문서 정리라 원본 동작과 상관없어요 — 원본에 없음.

## AI가 정한 것

- 옛 경로는 뜻이 같은 새 자리로 바꿔요: 조사 · 모듈 지시서 · 대조표는 `docs/domain/origins.md`, 기획 · 원칙은 `docs/domain/product.md`, 결정은 `docs/domain/decisions.md`, 키 · 토스 API는 `docs/domain/external.md`, 규칙 파일은 `tools/pi-dev/`.
- 시험은 저장소 전체의 `crates/*/src`를 읽는 검사 하나로 둬요(모듈마다 두지 않음). 자리는 화면 · 저장소 경로 검사가 이미 있는 server예요.
- dev.md 계약 번호(E · V · C …)는 정의가 지워져 이름만 남아도 그대로 둬요(사용자 결정).
- 같은 정리의 비코드 일 — AGENTS.md 지도 · README · 설치 스크립트 · `deny.toml` · `.claude/` 경로 — 은 시험 없이 이 작업에서 같이 고쳐요.
- 검사기(`tools/pi-dev`) 일 — Codex 훅 · 훅 보안 보강 3개 · push 전 도장 먼저 보기 — 은 사용자 허락(2026-12-06)으로 이 작업 밖에서 고치고 단위 시험 · 자체 시험으로 확인해요.

## 기술 참고

- 줄 끝(CRLF/LF)을 바꾸지 않게 바이트 그대로 읽고 써요.
- server 시험 바이너리 묶기(빌드 시간 줄이기)는 따로 재고 정해요 — 이번 일이 아니에요.
