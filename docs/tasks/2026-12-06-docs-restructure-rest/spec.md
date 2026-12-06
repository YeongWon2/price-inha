# docs 정리 마무리

> 문서가 `docs/domain` · `docs/tasks` 둘뿐이어도 검사기 · 훅 · 코드 주석이 모두 새 자리를 가리키게 돼요.

## 요구사항

- 지워진 `docs/dev` · `docs/product` · `docs/research` · `docs/images`를 가리키는 곳이 하나도 없어야 해요.
- `cargo pi verify --full`이 0으로 끝나야 해요.

## 작업내용

(다음 세션에서 모듈별로 나눠 채워요. 할 일 목록은 아래 "남은 일"에 있어요.)

## 원본 동작 근거

- 문서 정리라 원본 동작과 상관없어요 — 원본에 없음.

## AI가 정한 것

- 이 세션(2026-12-06)에서 한 것: 도메인 문서 넷과 틀, toml을 `tools/pi-dev/`로, 그래프 파이프라인(R/N1~N3 · `red` · `pipeline`) 제거, 검사 4를 작업 잠금 지문으로, 검사 5 제거, 5b는 `docs/domain/origins.md`, `task move`/`close` 승격, 훅 보안 보강(`..` 경로 탈출 · git 전역 옵션으로 커밋/푸시 검사 우회), README 화면 그림을 `assets/screens/`로.
- 남은 다른 일: 개인 위키(`~/Desktop/wiki/yw-wiki`)에 이번 작업 정리 — yw-wiki-update 흐름, RAW 수정 파일 2개는 건드리지 않음.

## 남은 일

#### pi-dev

- (2026-12-06 세션에서 단위 시험 51개는 통과, 고정 저장소 시험(`tests/selftest`)은 끝까지 못 돌림) `cargo pi selftest`를 돌리면 새 구조(작업 잠금 지문 · `docs/domain/origins.md`)로 모든 경우가 통과해요.
- 훅 실행 파일(`tools/pi-dev/target/release/pi-dev`)을 다시 빌드하면 훅이 `tools/pi-dev/graph.toml`을 찾아 순서 검사를 다시 해요(지금 옛 실행 파일은 `docs/dev/graph.toml`을 못 찾아 그냥 통과시켜요).

#### 저장소 문서 · 설정

- `AGENTS.md` 지도를 `docs/domain/*` · `tools/pi-dev/architecture.toml` · `graph.toml` · `tools/pi-dev/templates/` · 작업 흐름(`task new → fill → test --lock → done → verify → move → close`)으로 바꿔요. 규칙 8은 "원본 동작 근거는 `docs/domain/origins.md`"로 바꿔요.
- `README.md` 152줄(키 안내 → `docs/domain/external.md`) · 318~325줄(문서 표 → domain 네 문서)을 고쳐요.
- `install.sh` 9줄 · `install.ps1` 12줄 · `deny.toml` 1줄 · `tools/pi-dev/Cargo.toml` 1줄 주석의 옛 경로를 고쳐요.
- `.claude/` 안 파일에 옛 경로가 있으면 고쳐요(`grep -rn 'docs/(dev|product|research|images)' .claude`).

#### crates (src만)

- `crates/*/src` 주석의 옛 문서 경로(약 213개 파일)를 `docs/domain/*`로 바꿔요. `crates/*/tests`는 건드리지 않아요(잠긴 시험).
- 코드가 가리키는 dev.md 계약 번호(E 494 · V 326 · C 182 · N 155 · M 74 · D 55 · T 47 · F 45건)는 정의가 지워져 이름만 남아요 — 사용자가 그대로 두기로 했어요. 고치지 않아요.

#### 훅 보안 보강 (2026-12-06 자동 보안 검토)

- `task test`가 이미 잠긴 시험의 지문을 덮어쓰지 못하게 해요. 다시 잠그려면 사람만 쓰는 `--relock`을 두고, 훅은 에이전트의 `--relock`을 막아요. 저장하는 `file`은 `rel_path`처럼 정규화해요(`src/flow/task/cmd.rs`).
- Bash로 잠긴 시험 파일에 쓰는 것(`sed -i` · `>` · `mv` 등)도 `order-tests-locked`로 막아요(`writes_to`가 `locked_files`를 봄, `src/flow/order.rs`).
- 하위 에이전트의 커밋 · push 막기를 더 단단하게: 감싸는 명령(`xargs` · `timeout` · `nice` · `eval` · `watch` · `sh -c` · `bash -c`)을 건너뛰고, 명령 전체에 `git … commit|push`가 보이면 막는 예비 검사를 두고, `-c alias.*`와 모르는 하위 명령은 하위 에이전트에게 거절해요.

#### push 전 검사 속도

- 2026-12-06 push 때 검사 0번(자체 시험 도장 없음)으로 9분 돈 뒤에야 막혔어요. 도장이 없으면 시험을 돌리기 전에 바로 멈추게 해요.
- 캐시가 빈 server 크레이트 시험 빌드가 가장 오래 걸려요(시험 파일 약 70개). 시험 바이너리를 묶거나 빌드를 줄이는 방법을 찾아요.

## 기술 참고

- 다음 세션 시작: 이 문서를 읽고 `cargo pi task check 2026-12-06-docs-restructure-rest` → 사람 동의 → `task fill`.
- 긴 검사(`selftest` · `verify --full`)는 백그라운드로 돌려요.
