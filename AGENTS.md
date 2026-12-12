# 가격인하 작업 지도

AI 에이전트 기반 자율 주식 투자 시스템. 서버는 Rust 한 프로그램, 화면은 웹이다.
이 파일은 지도다. Codex는 이 파일을, Claude Code는 이 파일을 불러오는 `CLAUDE.md`를 읽는다 — 규칙은 하나다.
문서는 `docs/domain`(코드에 없는 지식) · `docs/tasks`(지금 하는 작업) 둘뿐이고, 나머지는 코드와 git 기록이 맡는다.

| 알고 싶은 것 | 문서 |
|---|---|
| 무엇을 왜 만드나 · 바꿀 수 없는 원칙 | `docs/domain/product.md` |
| 사용자와 정한 것과 그 까닭 | `docs/domain/decisions.md` |
| 원본(Hermes · DeskRPG · OpenClaw)에서 따른 동작 · 다르게 한 까닭 | `docs/domain/origins.md` |
| 바깥 서비스(토스 · AI · 자료 · 키) | `docs/domain/external.md` |
| 지금 하는 작업(명세 · 진행 장부) | `docs/tasks/<id>/spec.md` · `progress.md` |
| 저장소 약속(이름 · 규칙 · 그래프 파일 자리 · 저장소 검사 — 모듈은 실행기가 감지) | `workflow/project.toml` |
| 아키텍처 · 컨벤션 규칙 (기계가 검사) | `workflow/architecture.toml` |
| 모듈 순서 · 돈 · 안전 모듈 · 에이전트 한도 | `workflow/graph.toml` |
| 명세 · 도메인 문서 틀 | `tools/pi-dev/templates/` |
| 명세 작업내용 쓰는 법(좋은 예 · 나쁜 예) | `tools/pi-dev/templates/spec-rules.md` |

## 작업 흐름

`cargo pi task new <YYYY-MM-DD-이름> --module <모듈>` → 명세 쓰기 · `task check` → **사람 동의** → `task fill` →
할 일마다 `task test <번호> <시험 파일>`(red 증명 · 잠금) → 구현 → `task done <번호>` →
`cargo pi verify --affected` → 검토 → `task move <id>`(결정 · 근거를 `docs/domain/`으로) → `task close <id>`.
작업 문서는 모듈 코드(`crates/<모듈>/`)를 고칠 때만 연다. 검사기(`tools/pi-dev`) · 루트 설정은 작업 문서 없이 고치고 결정은 `docs/domain/decisions.md`에 바로 적는다. 채우지 않은 틀은 `cargo pi task drop <id>`로 지운다(손으로 지우지 않는다).

## 반드시 지키는 것

1. 구현은 위 작업 흐름의 순서로만 한다: 테스트 먼저(red) → 구현(green) → 기계 검사 → AI 검토 → 사람 확인.
   수정 전 훅(Claude Code `.claude/settings.json` · Codex `.codex/hooks.json`, 둘 다 `tools/pi-dev` 바이너리)이 순서를 어기는 편집 · 명령을 막고 `[순서] 규칙 — 왜 · 풀려면` 한 줄로 알린다. 에이전트는 한 번에 하나(`graph.toml` `max_agents`), 작은 일은 직접 한다.
2. 끝났다는 기준은 `cargo pi verify`가 0으로 끝나는 것이다. 말로 끝났다고 하지 않는다.
   관문(결정 44 · 46): **커밋 전**(`cargo pi gate pre-commit` — fmt · 비밀 · 끈 곳 · 잠긴 시험, 몇 초), **push 전**(`cargo pi gate pre-push` — 원격 가지로 나눈다. 보통 가지(feat/* · fix/* …)는 순서 판정 · `verify --affected --light`의 fmt · tsc · 린트 · 규칙만, clippy · 시험 없음. 무거운 가지(`workflow/project.toml` `[gate] heavy_branches` — main · develop · stage)는 배포 전과 같은 무거운 검사), **배포 전**(`cargo rel release`가 부르는 `cargo pi gate pre-release` — 자체 시험 · 직전 릴리스 태그 뒤 영향 범위 전체 clippy · 시험 · e2e · red 증명). 무거운 검사는 무거운 가지 push와 배포 전에만 돈다 — 평소 작업은 보통 가지에 push한다.
   영향 범위는 바뀐 파일과 import · 실행 · 읽기로 이어진 시험 대상만(대상마다 근거 한 줄 — 근거를 못 만들면 넓히지 않고 멈춤. 규칙 · 정적 검사는 늘 전부)이고, 캐시(같은 입력 지문으로 통과한 검사는 다시 돌리지 않음)를 쓰며 건너뛴 것은 출력에 밝힌다. 캐시 없이 전부 보려면 `cargo pi verify --full --no-cache`.
3. red 뒤에는 `crates/<모듈>/tests/`의 잠긴 시험을 고치지 않는다(셸로 쓰는 것도 막힌다). 테스트가 틀렸으면 `cargo pi task unlock <시험 파일> --why "<까닭>"`로 풀고(남은 일만, 까닭은 장부에 남는다) 고쳐서 `task test`로 다시 잠근다. `--relock`은 사람만 쓴다.
4. 비밀번호 · 토큰 · API 키 · 계좌번호를 코드 · 테스트 · 문서 · 기록 어디에도 넣지 않는다.
5. 테스트는 실제 증권사 · AI 서버를 부르지 않는다. 로컬 가짜 서버만 쓴다.
6. 계좌는 직접 만든 모의계좌(`pi-paper`)뿐이다. 실제 증권사로 주문을 보내는 코드를 만들거나 실행하지 않는다.
7. 모듈은 자기 폴더(`crates/<모듈>/`)만 고친다. 구조와 컨벤션은 `workflow/architecture.toml`을 따른다.
   `cargo pi verify`가 어긴 곳을 `[규칙 번호] 파일:줄 · 왜 · 고치기`로 알려 주면 그대로 고친다. 규칙과 검사 실행기(`tools/pi-dev`)는 사람이 허락할 때만 고친다.
8. 원본에서 가져오는 기능은 **원본과 같은 동작**으로 만든다. 원본 동작 근거는 `docs/domain/origins.md`에 있다. 원본과 다르게 만들려면 까닭(사용자 결정 · 결정 번호)이 있어야 한다. 원본의 코드는 옮기지 않는다(동작만 같게).
9. 명세와 다르게 만들어야 하면 임의로 바꾸지 말고 멈추고 묻는다.
10. 커밋 메시지와 사용자에게 하는 말은 한국어. push와 force push는 사용자가 말할 때만. 하위 에이전트는 커밋 · push 하지 않는다.
