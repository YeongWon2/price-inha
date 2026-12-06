# 개발 도구 CLI (`pi-dev`) 설계

`scripts/`의 bash · Python 스크립트 13개(4,154줄)와 `.githooks/pre-push`가 하던 검사 · 관문 · 파이프라인 · 릴리스를 Rust 실행 파일 하나로 옮긴다.
근거: 사용자 결정(`decisions.md` 2026-12-06 절), 개인 위키 `모먼트 레터 방식 - 프로젝트 안 Rust CLI 하나가 검사 · 관문 · 훅 · 파이프라인을 맡는다`(규칙 1~20), 순서 판정 · 훅 구조는 개인 위키 원본 노트 `0.RAW/1.NOTES/fe-ai-workflow-파이프라인-구조.md`(QMIT 키트 PR #220 기준, 2026-12-06 — 사용자 "이 구조면 좋겠는데").

- **목표**: 윈도 · 맥에서 같은 명령, 같은 판정. bash · Python 없이 돈다. 가볍다.
- **바꾸지 않는 것**: 그래프의 노드와 통과 조건(R → N1 → G1 → N2 → G2 → N3 → G3, 노드마다 다른 에이전트), `architecture.toml`의 규칙, 결정 1~14.
- **바꾸는 것**: 실행 도구(bash · Python → Rust), 그리고 일의 단위와 기록 문서 — 모듈 지시서의 "N차" 절 대신 작업마다 `docs/tasks/<id>/spec.md` · `progress.md`(1장 "작업 문서", 사용자 "spec/progress로").

## 1. 요구 (PD 번호)

### 위치와 실행

| 번호 | 요구 |
|---|---|
| PD1 | CLI는 `tools/pi-dev/`의 크레이트 하나다. 제품 워크스페이스(`crates/*`)와 따로 자기 `[workspace]`를 가진다. 제품 빌드 · 제품 의존 목록 · "실행 파일은 price-inha 하나" 규칙에 섞이지 않는다 |
| PD2 | 부르는 법은 `cargo pi <명령>` 하나다. `.cargo/config.toml`의 별칭 `pi = "run -q --release --manifest-path tools/pi-dev/Cargo.toml --"`. 소스가 바뀌면 cargo가 다시 빌드하므로 따로 실행기 스크립트를 두지 않는다. 윈도 · 맥이 같다. 별칭의 상대 경로는 지금 폴더 기준이라 **저장소 루트에서 부른다**(P0 확인: `crates/server/`에서 부르면 `manifest path … does not exist`). 훅 · 관문은 루트에서 부르므로 문제없다. 실행 파일은 지금 폴더가 아니라 `git rev-parse --show-toplevel`로 루트를 찾는다 |
| PD3 | git 훅(`.githooks/pre-push`)은 `cargo pi gate pre-push` 한 줄만 부르고 결과를 그대로 돌려준다. git 훅에는 제한 시간이 없어 빌드해도 판정이 통과로 바뀌지 않는다. 위키 6번의 "훅에서는 빌드하지 않는다"는 제한 시간이 있는 편집 훅(Claude · Codex)에 쓰는 규칙이고, 편집 훅(PD35)은 빌드된 바이너리를 직접 부른다(PD36). CLI가 빌드되지 않으면 push를 막는다(fail-closed, 위키 8) |
| PD4 | 전역 설치를 하지 않는다. 산출물은 `tools/pi-dev/target/`(커밋 제외), 상태 · 캐시는 지금처럼 `.pipeline/`이다 |

### 가볍게

| 번호 | 요구 |
|---|---|
| PD5 | 바깥 의존은 `serde` · `serde_json` · `sha2` · `hex`(이미 승인된 것)와 새로 `toml` · `regex` 둘뿐이다(판은 5장). `toml`은 기본 기능을 끄고 `parse` · `serde` · `std`만, `regex`는 `std` · `unicode-perl`만 켠다. 인자 해석 · 시각 · 임시 폴더 · 파일 잠금(`File::lock`)은 표준 라이브러리로 한다. clap · chrono · tokio · HTTP 크레이트는 쓰지 않는다 |
| PD6 | 네트워크가 필요한 곳(공급망 발행일)은 운영체제에 들어 있는 `curl`(윈도 10+ `curl.exe`, 맥 `/usr/bin/curl`)을 프로세스로 부른다. TLS 크레이트를 들이지 않는다 |
| PD7 | 빌드 설정: 자기 코드 `opt-level = 1` · `codegen-units = 256`, 의존 `opt-level = 3`(위키 20). release 프로필도 같은 값이다 |
| PD8 | 한 크레이트 안을 모듈 층으로 나눈다: `core`(프로세스 · git · 경로 · 지문 · 잠금 · 출력) → `model`(설정 읽기 · 크레이트 그래프) → `check`(arch · fmt · clippy · test · web · 비밀 · 공급망) → `flow`(affected · verify · red · pipeline · release · nightly) → `main`. 아래 층이 위 층을 쓰면 단위 시험이 막는다. 크레이트를 여럿으로 나누지 않는 것은 위키 3번과 다르다 — 까닭: 사용자 "경량성 중요"(빌드 단위와 링크를 줄인다) |
| PD9 | 실측 목표(이 맥, 경과 시간): 깨끗한 빌드 30초 안, 잎 모듈 한 파일 고친 뒤 다시 빌드 5초 안, `cargo pi --help` 0.3초 안(빌드 끝난 뒤), 모두 캐시된 `cargo pi verify --affected` 3초 안, release 바이너리 5MB 안. 넘으면 실측을 남기고 알린다(판정은 아님) |

### 윈도 · 맥

| 번호 | 요구 |
|---|---|
| PD10 | 셸을 거치지 않는다. 외부 프로그램은 `Command`에 인자 배열로 넘긴다. 윈도에서 `npm` · `npx`는 `.cmd`를 찾아 부른다 |
| PD11 | 경로는 안에서 늘 `/`로 다룬다. cargo · git 출력의 `\`는 `/`로 바꾸고, git은 `-c core.quotePath=false`로 불러 한글 경로를 그대로 받는다 |
| PD12 | 임시 폴더는 `std::env::temp_dir()` 아래 자기 이름 폴더에 만들고, 끝나면(실패 포함) 지운다. `/tmp` 고정 경로를 쓰지 않는다 |
| PD13 | 출력은 UTF-8 · LF로 고정한다. 색은 쓰지 않는다 |
| PD14 | 모든 하위 명령이 윈도 · 맥에서 돈다. 예외는 셋뿐이고 명령이 이유를 찍고 멈춘다: `release-all`(교차 빌드 도구 zig · mingw가 있는 맥 전용), `test-install`의 sh 경우(sh가 없으면 그 경우만 건너뜀, 이유를 남김), `nightly`의 도구가 없을 때 |

### 옛 동작과 같게

| 번호 | 요구 |
|---|---|
| PD15 | 명령 대응은 2장 표와 같다. 옵션 · 종료 코드 · 읽고 쓰는 파일은 옛 스크립트와 같다 |
| PD16 | 출력 문구는 계약이다. `✓ 이름`, `✗ 이름 — 고치기: …` + 꼬리, `건너뜀: … — 까닭(…)`, `✗ [규칙ID] 파일:줄` + `왜:` · `고치기:`, 마지막 줄 `G1/G2 통과 · 실패`를 바이트 단위로 같게 낸다. `pipeline`의 실패 모듈 매기기와 같은 실패 서명이 이 문구에 기댄다 |
| PD17 | 영향 범위 규칙(넓힘 대상 경로, `Cargo.lock` 판 줄, `tests/`만 바뀐 경우, RISK 모듈 7개 늘 포함, focus · wip, 화면 vitest · e2e 고르기)은 `affected.py`와 같다. 모듈 목록은 `graph.toml`에서 읽고 `lib.sh`의 `ALL_MODULES` 문자열 파싱은 없앤다 |
| PD18 | 캐시는 `.pipeline/cache/passed.json` 형식(`{단위: [{fp, items, at}]}`, 단위마다 40개)을 그대로 쓴다. 지문은 git 객체 id와 도구 판으로 만들되, **그 단계가 읽는 모든 입력**을 키에 넣는다(위키 12). 규칙 입력의 지문은 `scripts/*`가 아니라 `tools/pi-dev/src/**` · 설정 파일로 바꾼다. 바꾸는 날 `cargo pi cache clear`로 옛 캐시를 비운다 |
| PD19 | 흔들림 다시 돌리기(5개 이하, RISK 모듈 제외, 흔들려 통과한 모듈은 캐시에 남기지 않음)와 `.pipeline/flaky.json` 형식은 그대로다 |
| PD20 | 결과가 0건인 시험은 통과가 아니다. G1은 시험 수가 0이면 실패, G2는 고른 모듈의 시험이 한 건도 돌지 않으면 실패다(위키 16) |
| PD21 | 상태 파일 `.pipeline/state.json`과 잠금 `.pipeline/lock`은 형식 그대로다. 잠금은 지금처럼 명령 전체를 감싼다. 기록 파일은 잠근 뒤 디스크의 최신 내용을 읽어 항목별로 합쳐 쓴다(위키 14) |
| PD22 | 옛 결함은 따라 하지 않고 고친다(같은 동작의 예외, 고친 내용은 시험으로 잠근다): red 태그 확인은 `.git/refs` 파일 대신 `git rev-parse`, porcelain 경로의 따옴표 · 8진 이스케이프, 공백 있는 파일 이름, 맥 기본 bash 3.2에서 `verify.sh --affected`를 `--base` 없이 부르면 `aff[@]: unbound variable`로 죽는 것(2026-12-06 확인 — 기준 없으면 `origin/main`) |
| PD31 | CLI는 자기 `tools/pi-dev/Cargo.lock`을 가진다. 공급망 검사(발행일 14일 · `security_fixes`), `cargo deny`(루트 `deny.toml` 그대로), pre-push의 lock 변경 감지가 이 lock도 본다. 판은 `tools/pi-dev/Cargo.toml`의 `[workspace.dependencies]` 한 곳에 둔다(결정 5와 같은 뜻). P0 ~ P6 동안 옛 스크립트는 이 lock을 보지 못하므로, 조정자가 의존을 바꿀 때마다 `cargo deny --manifest-path tools/pi-dev/Cargo.toml check`(루트 `deny.toml`)와 판마다 crates.io 발행일을 손으로 본다 |
| PD32 | `tools/`는 영향 범위 계산에서 "그 밖의 파일"이라 바뀌면 전체를 돈다(`scripts/`와 같은 대우). P1 ~ P8의 CLI 커밋은 push 때 제품 시험 전체를 돈다 — 알고 받아들이는 비용이다. P9에서 CLI가 자기 영향 범위를 맡으면 `tools/pi-dev/`만 바뀐 경우 CLI 시험 + 정적 검사 + selftest로 줄인다 |

### 작업 문서 (spec · progress)

QMIT 키트의 작업 문서 구조를 따른다(원본 노트 3 · 4장). 일의 단위는 모듈의 "차수"가 아니라 **작업**이고, 한 작업이 여러 모듈을 열 수 있다.

| 번호 | 요구 |
|---|---|
| PD40 | 작업마다 `docs/tasks/<id>/spec.md`와 `progress.md`를 둔다. `<id>`는 `YYYY-MM-DD-<영문 짧은 이름>`. 틀은 `tools/pi-dev/templates/`에 두고 실행 파일에 넣는다(`include_str!`) |
| PD41 | `spec.md` 칸: 제목 · 한 줄 · 요구사항 · 작업내용(모듈마다 `### <모듈>` 절, 글머리 하나 = 확인 하나 = 시험 하나) · 필수 번호(`dev.md` 번호 — 시험의 `// 검증:`이 덮어야 함) · 원본 동작 근거(`docs/research/…` 또는 `원본에 없음`) · 대조(다시 여는 모듈만 — 지금 GR 표와 같은 형식 · 같은 판정 넷 · "지움" 근거 규칙) · AI가 정한 것 · 기술 참고(큰 변경만, 글머리 셋까지) · 흐름(있을 때 mermaid). 문장 · 길이 규칙은 키트와 같다(해요체, 제목 25자 · 요구사항 · 작업내용 70자 · 기술 참고 100자). 다른 문서(`docs/dev/*` 등)는 지금처럼 한다체 |
| PD42 | `progress.md` 칸: 진행 한 줄 · 남은 일(`### N. <묶음>` 아래 `- [ ] N-M <스펙 문장 그대로> (<모듈>)`) · 완료(`- [x] N-M …` + `- 검사: <시험 파일>`) · 확인요청에 남길 것 · 약속과 결정. 표와 주석을 쓰지 않는다. **명령으로만 쓴다**(order-progress) |
| PD43 | 명령: `task new <id>`(spec 틀) · `task check [<id>]` · `task fill <id>`(사람 동의 뒤, 스펙 작업내용 → 남은 일) · `task test <번호> <시험 파일>`(기준 커밋에서 그 시험이 실패함을 증명하고 잠금 — 리팩터링 작업은 `--lock`으로 양쪽 통과) · `task done <번호>`(그 시험과 검사가 통과해야 완료로 옮김) · `task add "<문장>" [--after N-M 또는 --first]` · `task note "<글>"` · `task edit-note <순번> "<글>"` · `task remove-note <순번>` · `task move <id>`(약속과 결정 → `decisions.md`, 끝난 작업 한 줄 → 각 모듈 지시서) · `task close <id>`(작업 문서를 지우는 커밋) · `task fill <id> --reset`(복구, PD38) |
| PD44 | 그래프와의 관계: R(다시 연 모듈만) → spec의 대조 표, GR은 그 표를 본다. N1 → 할 일마다 `task test`(모듈마다 병렬). G1 → 모든 할 일에 잠긴 시험이 있고 필수 번호가 다 덮였다. N2 → 구현하고 `task done`. G2 → 모든 할 일이 완료이고 `verify --affected`. N3 → spec과 바뀐 코드를 읽기 전용으로 본다. G3 → 사람이 "확인요청에 남길 것"을 보고 커밋 · push를 정한다. 노드마다 다른 에이전트 규칙(pipeline.md 3장)은 그대로다 |
| PD45 | `.pipeline/state.json`은 기계 상태(작업별 노드 단계 · 실패 서명 · 모델 승급)로 남고, 사람이 읽는 장부는 `progress.md`다. 둘은 같은 명령이 함께 쓰고, `task check`가 어긋남을 잡는다 |
| PD46 | 모듈 지시서 `docs/dev/modules/<m>.md`는 모듈 길잡이(원본 동작 근거 · 만드는 것 · 모양 · 하지 않는 것 · 필수 번호 · 끝난 일 한 줄 목록)로 남는다. 새 "N차" 절은 쓰지 않는다. 옛 차수 절은 지금처럼 `tidy` 한 줄 형식 그대로 둔다(옮기지 않는다) |
| PD47 | 쓰는 명령은 `task check`가 거절할 글(빈칸 꺾쇠 `<…>`, 문장 · 길이 규칙 위반, 스펙에 없는 할 일)을 **쓰기 전에** 같은 판정 함수로 거절한다(키트 버그 1 ~ 3을 처음부터 막음). 진행 문서가 어긋나도 메모 고치기 · 지우기와 `--reset`은 돈다(키트 버그 4 · 5) |
| PD48 | 작업 문서는 일이 끝나면 지운다: `task move` 뒤 `task close`가 `docs/tasks/<id>/`를 지우는 커밋을 만든다. 남은 작업 문서가 있으면 `release`가 막는다(키트의 "main 전 삭제"를 이 저장소는 릴리스 전으로 — main에 바로 커밋하는 방식이라서) |
| PD50 | 에이전트는 하나씩 차례로 돈다(2026-12-06 사용자 "에이전트 생성을 최소로 해서 순차적으로 작업해야해 … cli에서 판단할수있게넣어"). 수정 전 훅이 `Agent` · `Workflow` 도구 호출을 보고, `.pipeline/agents.json`에 적힌 도는 에이전트 수가 `max_agents` 이상이면 막는다. 띄울 때 적고 `SubagentStop` 훅에서 지운다. 끝 알림을 놓친 기록은 2시간 뒤 낡은 것으로 보고 버린다(막힌 채 남지 않게). 조정자가 몇 번의 도구 호출로 할 수 있는 일은 에이전트를 띄우지 않고 직접 한다 |
| PD49 | 동의는 사람이 채팅으로 긍정한 것을 AI가 판단한다. 도구는 동의를 기록 · 검증하지 않는다(키트와 같음). 대신 `task fill` 앞에는 사람에게 스펙을 보여 주라고 프롬프트 훅이 안내한다 |

### 훅 · 관문

| 번호 | 요구 |
|---|---|
| PD23 | `cargo pi gate pre-push`는 stdin의 ref 줄마다 따로 판정하고 실패를 누적한다. 지우는 push는 건너뛰고, 새 브랜치는 `origin/main` 기준이다. lock 파일이 바뀐 push에서만 공급망 발행일과 `cargo deny check advisories`를 보고, 네트워크 오류만 경고로 내린다 |
| PD24 | 느린 검사(테스트 · clippy · 화면)는 관문(push 전, G1 · G2)에서만 막는다. 편집 훅은 빠른 순서 판정(PD34)만 막고, 그 밖은 알리기만 한다 |
| PD33 | 순서 판정은 한 모듈(`flow::order`)의 함수 하나다. 수정 전 훅(PD35)과 `gate pre-push`가 같은 함수를 부른다. QMIT 키트의 세 자리(훅 · push · CI) 가운데 CI는 결정 10으로 없어 두 자리다 |
| PD34 | 판정 규칙(지금 그래프 규칙을 수정 전으로 당긴 것, 뜻은 같다). 막을 때 문구는 `[순서] <규칙> — 왜 · 풀려면: <cargo pi 명령>` 한 줄이다: **order-intake** 동의 뒤 채운(`task fill`) 작업이 없는데 `crates/`를 고치려 함 → `cargo pi task new …` / **order-test-first** 할 일의 시험이 red로 잠기기(`task test`) 전에 그 모듈 `src/`를 고치려 함 / **order-progress** `progress.md`를 명령 밖에서 고치거나 지움 / **order-scope** 진행 노드의 `writes` 밖(그래프 `scope`와 같은 판정) / **order-tests-locked** G1 뒤 `crates/<모듈>/tests/` 고치기(AGENTS 3) / **order-ledger** `.pipeline/` · `red/*` 태그를 명령 밖에서 쓰거나 지우기 / **order-bypass** `--no-verify`, 하위 에이전트의 직접 `git commit` · `git push`(커밋은 실행기 · 조정자만 — pipeline.md 3장. 훅 입력으로 하위 에이전트를 가를 수 있는지는 P8b에서 확인하고, 가를 수 없으면 이 규칙은 `--no-verify`만 막는다) / **order-agents** 다른 에이전트가 도는 중에 새 에이전트(`Agent` · `Workflow` 도구)를 띄우려 함 — 한도는 `graph.toml` `max_agents`(기본 1, 사용자 "컴퓨터 부하가 생기지않게 … 순차적으로", PD50). 판단이 필요한 것(요청 종류, 사람의 동의)은 도구가 정하지 않고 안내만 한다 |
| PD35 | Claude Code 훅(`.claude/settings.json`, 저장소에 커밋): SessionStart → `hook session-start`(상태 · 다음 할 일 3줄), UserPromptSubmit → `hook prompt`(한 줄 상태 + 요청 종류 기준: 조사 · 질문이면 파이프라인을 열지 않고 근거를 붙여 답함, 코드 변경이면 `start`부터), PreToolUse Edit · Write · MultiEdit · NotebookEdit → `hook pre-edit`, Bash → `hook pre-bash`, Task → `hook pre-agent`, SubagentStart · SubagentStop → 에이전트 수 맞추기. 거부만 내고(`permissionDecision: "deny"`) 허용은 내지 않는다. Codex 사본(`.codex/hooks.json`)은 같은 원본에서 만들고 어긋나면 `arch`가 막는다 — 이번에는 Claude만, Codex는 5장 후보 |
| PD36 | 편집 훅은 빌드하지 않고 `tools/pi-dev/target/release/pi-dev[.exe]`를 직접 부른다. 바이너리가 소스보다 낡았으면 그 바이너리로 판정하고 "낡음 — `cargo pi --help`로 다시 빌드" 한 줄을 덧붙인다(CLI 자신을 고치는 중에 훅이 스스로 막혀 풀 수 없게 되는 것을 피한다). 바이너리가 아예 없으면 `tools/pi-dev/**` 고치기만 허용하고 나머지 수정은 막는다(fail-closed) |
| PD37 | 훅 하나 50ms 안(목표, 넘으면 실측을 남기고 알림). 훅은 파일 몇 개(`state.json` · `graph.toml`)만 읽고 git · cargo를 부르지 않는다 |
| PD38 | 막다른 길을 만들지 않는다(QMIT 키트 2026-12-06 결정 — 키트가 만든 막힘은 키트 명령으로 풀려야 한다): ① 쓰는 명령은 `check`가 거절할 내용을 **쓰기 전에** 같은 판정 함수로 거절한다. ② 상태가 어긋나도(`state.json` 형식 오류 · 지운 태그) `cargo pi pipeline repair <모듈>`이 돌아 마지막 커밋 · 태그에서 상태를 다시 만든다 — 끝낸 단계는 그 검사를 다시 돌려 통과한 것만 되살린다. ③ 모든 거절 문구에 푸는 명령을 적는다. ④ 사람 손은 마지막 수단이고, 훅을 끄는 것은 사람만 한다(설정 파일) |
| PD39 | QMIT 키트에서 실제로 난 오판을 처음부터 막는 시험을 둔다: 기준 커밋 실행에 CLI 환경 변수가 새어 거짓 통과, red가 다른 종류 시험(e2e spec)을 집어 거짓 통과, 변수로 경로를 짚는 셸 쓰기(`f=…; > $f`)는 훅이 못 봄 — 이것은 한계로 적고 `pre-push`가 사후에 잡는다 |

### 검사기 자체

| 번호 | 요구 |
|---|---|
| PD25 | `selftest.py`의 경우들은 `tools/pi-dev/tests/`의 Rust 통합 시험으로 옮긴다. 가짜 저장소를 임시 폴더에 만들고 같은 기대 문구로 본다. 아키텍처 규칙마다 일부러 어긴 표본이 있어야 하고, 없으면 시험이 실패한다 |
| PD26 | `.pipeline/selftest.ok`(검사기 지문)는 `cargo pi selftest`가 통과할 때 적는다. 검사기 소스 · 설정이 바뀌면 verify가 다시 돌리라고 막는다(지금과 같음) |
| PD27 | 바꿔 끼우기 동안 짝 시험: 같은 커밋 · 같은 입력으로 옛 스크립트와 새 명령을 나란히 돌려 종료 코드와 출력(시각 · 지문 값 제외)을 비교한다. 맥에서 돈다. 다 같아진 뒤에만 연결을 바꾸고 옛 스크립트를 지운다 |
| PD28 | CLI 자신의 정적 규칙: 워크스페이스와 같은 lint(unsafe 금지 · unwrap/expect/panic 금지 등)에 clippy `pedantic`을 더한다. 끄는 규칙은 이유 한 줄. 파일 500줄 · 함수 80줄(`architecture.toml [limits]`)을 CLI 소스에도 시험으로 건다 |

### 예외 (Rust로 하지 않는 것)

| 번호 | 요구 |
|---|---|
| PD29 | 화면 검사(tsc · eslint · vitest · vite build · Playwright e2e)는 Node 도구라 npm을 부른다. 이것만 Node에 기댄다(위키 예외와 같은 형태) |
| PD30 | `install.sh` · `install.ps1`은 제품의 설치 파일이라 그대로 둔다. `test-install`은 Rust가 가짜 `curl` · `wget` · `git`을 둔 폴더를 만들고 `sh install.sh`를 부른다 |

## 2. 명령 대응

| 지금 | `cargo pi …` | 비고 |
|---|---|---|
| `scripts/verify.sh [--full\|--affected] [--no-cache] [--base] [--focus] [--wip] [모듈…]` | `verify …` (같은 옵션) | `eval`한 계획 대신 안에서 구조체로 넘긴다 |
| `scripts/affected.py [--plan\|--record\|--tree-fp\|--deps]` | `affected …` | `--record`는 verify 안으로 들어가고, 손으로 쓰는 `plan` · `deps`만 남긴다 |
| `scripts/cargo_tests.py [--out] 모듈[:대상]…` | verify · red 안의 함수 | 명령으로는 `test 모듈[:대상]…` |
| `scripts/red.sh <모듈> [--lock]` | `red <모듈> [--lock]` | `PI_RED_BASE`는 `--base`로 |
| `scripts/check_arch.py [--only]` | `arch [--only]` | |
| `scripts/supply.py [--since] [--head] [--all] [--days] [--offline-fixture]` | `supply …` | |
| `scripts/pipeline.py <명령>` | `pipeline <명령>` (status · next · prompt · start · scope · gate · gate-batch · lock · review · resume · reopen · amend · tidy · flaky · cache clear) | 짧게 `cargo pi status` 등도 받는다 |
| `scripts/selftest.py` | `selftest` | 내용은 `cargo test`(PD25), 통과하면 지문을 적는다 |
| `scripts/nightly.sh {audit,mutants,coverage,stress,e2e,all}` | `nightly …` | 결과는 `target/nightly/` 그대로 |
| `scripts/release.sh` | `release [--dry-run] [--verified] [--target]` | 묶기는 윈도 `zip`이 없으면 PowerShell `Compress-Archive`. 해시는 sha2로 직접 |
| `scripts/release-all.sh <판>` | `release-all <판> [--dry-run]` | 맥 전용(PD14). Homebrew 경로를 고정하지 않고 PATH의 `rustup` |
| `scripts/test-install.sh` | `test-install` | PD30 |
| `.githooks/pre-push` | `gate pre-push` | 훅 파일은 바이너리를 부르는 몇 줄(PD3) |
| (없음) | `cache clear` | 캐시 비우기 |

## 3. 순서

아래 층부터 올리고, 층마다 시험 먼저(red) → 구현(green)으로 간다. CLI는 제품 모듈이 아니라 `graph.toml` 노드가 아니다. 조정자가 같은 규율로 차수를 연다.

| 단계 | 하는 일 | 끝 조건 |
|---|---|---|
| P0 | 옛 스크립트 실측(verify 전체 · 캐시 · pre-push · red 한 모듈 시간), `tools/pi-dev` 뼈대, `cargo pi` 별칭, 새 의존 승인 | 실측 표가 이 문서 4장에, `cargo pi --help` 동작 |
| P1 | `core` · `model` | 단위 시험, 층 시험 |
| P2 | `arch` | 짝 시험: 지금 저장소와 selftest 표본에서 옛 `check_arch.py`와 같은 출력 |
| P3 | `affected` + 캐시 | 짝 시험: 최근 커밋 20개 각각의 계획이 같다 |
| P4 | `test`(흔들림 포함) · `verify` | 짝 시험: `--full` · `--affected` · 모듈 지정 출력이 같다 |
| P5 | `red` · `pipeline` | 짝 시험: selftest의 그래프 경우가 같다 |
| P5b | 작업 문서 명령(PD40 ~ PD49) — 새 기능이라 짝 시험 대신 규칙마다 막는 경우 · 통과 경우 시험, 키트 버그 1 ~ 5 재현 시험 | `task` 명령 전부가 시험으로 덮인다 |
| P6 | `supply` · `gate pre-push` | fixture로 같은 판정 |
| P7 | `nightly` · `release` · `release-all` · `test-install` | dry-run 출력이 같다 |
| P8 | selftest를 Rust 시험으로(PD25) | 옛 경우 전부가 시험에 있다 |
| P8b | 순서 판정 · Claude 훅(PD33 ~ PD39) — 옛 스크립트에 없던 것이라 짝 시험 대신 규칙마다 막는 경우 · 막지 않는 경우 시험, 실제 훅 입력 JSON으로 시험 | 훅 50ms 실측, 이 저장소에서 한 차수(작은 변경)를 훅을 켠 채 끝까지 돈다 |
| P9 | 바꿔 끼우기: 훅 · 문서(`AGENTS.md` · `pipeline.md` · `docs/dev/prompts/*` · 지시서 안의 명령)를 `cargo pi`와 작업 문서 흐름으로 고쳐 쓰고, `graph.toml` 노드의 `writes`에 `docs/tasks/{task}/**`를 더하고, `scripts/` 삭제 — **삭제 전에 사용자에게 묻는다**. 이날부터 새 일은 작업 문서로만 연다 | `cargo pi verify --full --no-cache` 0 |
| P10 | 실측 다시(PD9), 윈도에서 확인(`cargo pi verify` · `red` · `gate pre-push` · `release --dry-run`) | 4장에 전후 표, 윈도 결과 |

## 4. 실측

P0 · P10에서 채운다. 같은 맥(Apple Silicon), 경과 시간.

| 무엇 | 옛 스크립트 (P0, 2026-12-06) | `cargo pi` (P10) |
|---|---|---|
| `verify --affected` (문서만 바뀜, 캐시 있음) | 5.9초 (P10에 다시 재니 7.49초) | 2.77초 |
| `verify --full` (캐시 있음) | 377초 | — (P10에는 `--full --no-cache`만 잼: 700초, G2 통과) |
| `check_arch` → `cargo pi arch` | 1.66초 (P10에 다시 잼 — P0의 0.13초는 잘못 잰 값) | 0.49초 (출력 바이트 같음) |
| `affected --plan --base HEAD~5` | 0.14초 | 0.04초 |
| CLI 깨끗한 빌드 (뼈대, release) | — | 11.7초 (P0) |
| `cargo pi --help` (빌드 끝난 뒤) / 바이너리 직접 | — | 0.30초 / 0.013초 (P0) |
| release 바이너리 크기 | — | 0.54MB (P0 뼈대) → 3.8MB (P10 전부) |
| 수정 전 훅 한 번 (`hook pre-edit`) | — | 약 7ms (목표 50ms) |
| 자체 시험 (옛 123건 + P5 그래프 사례, 고정 사본 하나에서 차례로) | — | 257초, 실패 0 |

P0 의존 확인: `Cargo.lock`은 루트 lock에서 시작해 같은 판을 쓰고(regex 1.13.1 · sha2 0.11.1 등), 새로 들어온 것은 `toml 1.2.2`(2026-11-21) · `toml_parser 1.1.6`(11-21) · `serde_spanned 1.1.3`(11-06) · `toml_writer 1.2.0`(11-04, lock에만 있고 빌드에는 안 쓰임)뿐이다. 모두 MIT OR Apache-2.0, 14일 지남. `toml` · `regex`는 `=`로 판을 고정했다(해결기가 14일 안의 새 판을 고르지 않게). 루트에서 `cargo deny --offline --manifest-path tools/pi-dev/Cargo.toml check licenses bans sources` 통과.

P10 정리:
- `regex`에 `perf-dfa` 기능을 켰다. 새 크레이트는 없고 `Cargo.lock`도 같다. 기능을 끈 채로는 모든 검사가 느린 PikeVM으로 돌았다.
- 유니코드 `\b`가 든 규칙은 ASCII 줄에서 유니코드를 끈 바이트 판으로 본다. 뜻은 같다.
- 규칙마다 같은 파일을 다시 읽지 않는다.
- 폴더를 훑을 때 `node_modules` · `.git`을 건너뛴다.
- `graph.toml` 노드의 `writes`에 `docs/tasks/{task}/**`를 더하지 않았다. 순서 판정이 작업 스펙(`docs/tasks/*/spec.md`)을 늘 허용하고, `progress.md`는 명령만 쓰기 때문이다(13장 order-progress).
- 윈도 실기 확인은 이 맥에서 할 수 없어 남았다(`docs/dev/backlog.md`).

## 5. 정할 것

| 무엇 | 추천 | 상태 |
|---|---|---|
| 새 의존 (결정 8: 사용자 승인, 14일 지난 판 — 기준일 2026-12-06이면 2026-11-22 이전 발행) | `regex 1.13.1`(2026-07-15): 루트 lock에 이미 있다(`regex-syntax` · `regex-automata` · `aho-corasick` · `memchr` 포함) — 새로 들어오는 크레이트 없음. `toml 1.2.2+spec-1.1.0`(2026-11-21, 1.2.3은 11-25라 14일 안): 루트에는 옛 `toml 0.5.11`만 있다. 새로 들어오는 것은 `toml 1.2.2` · `serde_spanned 1.1.3`(11-06) · `toml_parser 1.1.6`(11-21, 루트엔 1.1.5)이고, `toml_datetime 1.1.3` · `winnow 1.0.5` · `serde_core 1.0.229`는 이미 있다. `display` 기능을 끄므로 `toml_writer`는 들어오지 않는다. 라이선스는 모두 MIT/Apache-2.0(P0에서 `cargo deny`로 확인) | 승인(2026-12-06) |
| AGENTS 7번 "검사 스크립트는 고치지 않는다"의 예외 | 조정자만 이 설계의 차수로 검사기를 바꾼다. 규칙 파일의 뜻은 바꾸지 않는다 | 승인(2026-12-06) |
| `scripts/` 삭제 (P9) | 짝 시험이 다 같아진 뒤 지운다 | 지움(2026-12-06 사용자 "지운다"). 짝 시험 `tests/arch_parity.rs`도 함께 지움 |
| Claude 훅 · 순서 판정 | 한다(PD33 ~ PD39, 사용자 "이 구조면 좋겠는데") | 정함 |
| 작업 문서 형식 | spec/progress로 바꾼다(PD40 ~ PD49, 사용자 "spec/progress로" — 조정자는 지시서 유지를 추천했었다). 문장 규칙은 키트와 같은 해요체(조정자) | 정함 |
| Codex 훅 사본 | 이번에는 하지 않는다. Codex로 일할 때 다음 차수 | 후보 |
| QMIT 키트에서 가져오지 않는 것 | npm 패키지 배포 · `init` · `upgrade`(이 저장소 하나만 쓴다), GitHub CI · `release.yml`(결정 10), oxc · knip(Rust 저장소) | 정함 |
