# 작업 기록 — 2026-12-05 ~ 12-06 (윈도 이식 · v0.1.3 · 하네스 Rust 이전)

조정자가 남기는 작업 일지다. 무엇을 왜 했는지, 지금 어디에 있는지, 다음에 무엇을 하는지를 한곳에 둔다.
자세한 결정 근거는 `docs/dev/decisions.md` 결정 37 · 38, 남은 일 목록은 `docs/dev/backlog.md`, 사람이 할 일은 `docs/dev/status.md` 2장.

## 1. 한눈에

| 일 | 상태 | 어디에 |
|---|---|---|
| 윈도 실기 이식(5개 모듈) | **끝** — 모두 검토 통과, main에 있음 | 결정 37, 모듈 지시서 notify 7차 · secrets 11차 · ai 12차 · backup 8차 · server 50차 |
| `install.ps1` PS 5.1 인코딩 오류 | **끝** — UTF-8 BOM | 커밋 `396e037`(main) |
| v0.1.3 릴리스 | **끝** — 다섯 묶음, SHA 확인 | GitHub 릴리스 `v0.1.3` |
| 윈도 11 실기 확인 | **끝** — `install.ps1` 파일 실행 → `run --demo` 7878 응답 200 | status.md H4 |
| 하네스 Rust 이전 | **거의 끝** — 브랜치 `harness-rust`, main에 아직 안 합침 | 결정 38, 이 문서 3장 |

## 2. 윈도 이식과 v0.1.3 (끝)

### 2.1 왜
- 2026-12-05 이 윈도 PC에 v0.1.2를 설치했더니 서버가 바로 끝났다(notify의 VAPID 키 폴더를 여는 방식이 윈도에서 실패).
- 사용자: "window에서 다 수정해서 배포해도돼. 맥이랑 동일하게 동작되어도돼".

### 2.2 한 것
- **하네스를 윈도에서 돌게 함**(옛 Python · bash): `fcntl` → `msvcrt`, symlink → 정션, `npm.cmd`, CRLF 출력 → LF, cargo의 역슬래시 경로, `.gitattributes`(`* text=auto eol=lf`). 자체 시험 123/123.
- **모듈 이식**(실행기 절차대로 R → GR → N1 → G1 → N2 → G2 → N3 → review):
  - notify 7차: VAPID 폴더 잠금 — 유닉스는 그대로, 윈도는 프로세스 안 잠금.
  - secrets 11차 · backup 8차(동작 잠금 모드): 시험 준비만 윈도에 맞춤.
  - ai 12차: CLI 자식 프로세스 끝내기(윈도 `taskkill`), stdout을 끝까지 쥐기, 거둔 뒤 신호 안 보내기.
  - server 50차(동작 잠금 모드): 시험 준비만 윈도에 맞춤(권한 비트는 `cfg(unix)`, 드라이브 없는 `/…` 경로 상수, `env_clear` 뒤 `SystemRoot` 등 되살림, 가짜 CLI를 `.cmd`로, e2e가 `price-inha.exe`를 찾음).
  - 순환 의존(notify G2 ↔ server) 때문에 이식 차수의 G2만 결정 37 예외로 돌렸고, 마지막 server G2는 예외 없이 전체를 봤다.
- **맥북 전체 검사**(`verify --full --no-cache`): 컴파일 · clippy 경고 없음, 20개 모듈 시험 통과.
- **push**: main, 잠금 태그 `red/{notify,ai,secrets,backup,server}`(사용자가 직접 강제 push).
- **릴리스 v0.1.3**(맥북에서 `release-all 0.1.3`): 맥 arm64 · x86_64, 윈도 x86_64, 리눅스 x86_64 · arm64. 공개 주소로 받아 SHA-256 확인.
- **이 PC 재설치**: 릴리스의 `install.ps1`을 파일로 받아 Windows PowerShell 5.1로 실행 → v0.1.3 설치 → `price-inha run --demo`가 `http://127.0.0.1:7878`에서 200.
- **정리**: 이 PC의 `target/`(43.8GB) · `dist/` · `node_modules` · 임시 파일 · 실행기 프롬프트 파일을 지움.

## 3. 하네스 Rust 이전 (결정 38 — 거의 끝)

### 3.1 왜
- 사용자: "rust로 다 전부바꿔", 새 의존 "toml·regex 허락", 규칙 파일 "이번만 AI가 고침".
- 윈도에서 Python · Git Bash 차이로 하네스가 여러 번 깨졌다. 제품과 같은 언어 · 같은 도구(cargo)면 윈도 · 맥 · 리눅스가 같은 코드로 돈다.

### 3.2 무엇이 어떻게 바뀌나
- 옛 `scripts/*.py` · `scripts/*.sh`(약 4,200줄)를 루트의 `xtask/` 크레이트 하나로 옮겼다. 옛 `scripts/` 폴더는 지웠다.
- 부르는 법: `cargo xtask <명령>` (`.cargo/config.toml` 별칭).

| 옛 | 새 |
|---|---|
| `python3.14 scripts/pipeline.py …` | `cargo xtask pipeline …` |
| `bash scripts/verify.sh …` | `cargo xtask verify …` |
| `bash scripts/red.sh <모듈> [--lock]` | `cargo xtask red <모듈> [--lock]` |
| `python3.14 scripts/affected.py …` | `cargo xtask affected …` |
| `python3.14 scripts/cargo_tests.py …` | `cargo xtask cargo-tests …` |
| `python3.14 scripts/check_arch.py` | `cargo xtask check-arch` |
| `python3.14 scripts/supply.py …` | `cargo xtask supply …` |
| `bash scripts/release.sh …` / `release-all.sh` | `cargo xtask release …` / `cargo xtask release-all <판>` |
| `bash scripts/nightly.sh …` | `cargo xtask nightly …` |
| `bash scripts/test-install.sh` | `cargo xtask test-install` |
| `python3.14 scripts/selftest.py` | `cargo test -p xtask` (통과 지문은 `.pipeline/selftest.ok`) |
| `.githooks/pre-push` 몸통 | `cargo xtask pre-push` (훅은 몇 줄로 부름) |

- 그대로 둔 것: 사용자 컴퓨터에서 도는 `install.sh` · `install.ps1`, 화면(web) 코드, 상태 파일 `.pipeline/state.json` 형식(옛 · 새가 같은 파일을 읽고 쓴다), 캐시 위치.
- 새 의존: `toml`(1.2.2, `toml_parser` 1.1.6) · `regex`(1.13.1, 이미 잠금 파일에 있던 판) — `xtask` 전용, 제품 실행 파일에는 들어가지 않는다. 공급망 발행일(14일) 통과.
- `architecture.toml`: `[crates.xtask]`(`tool = true` — 실행 파일 · 오류 파일 규칙에서 뺀다).
- 모듈 차례는 `xtask/src/affected.rs`의 `MODULE_ORDER` 한곳(옛 `scripts/lib.sh` `ALL_MODULES`). 새 모듈은 여기와 `graph.toml`에 더한다.
- 영향 범위 · 지문: `xtask/`가 바뀌면 전체를 돌고 캐시가 깨진다.

### 3.3 어떻게 같은 판정임을 확인했나
- 네 갈래로 나눠 옮기고(검사기 · 영향 범위 · 관문 · 실행기/릴리스), 갈래마다 옛 스크립트와 같은 입력으로 출력 · 끝 코드를 대조했다.
  - check-arch: 깨끗한 상태 + 일부러 어긴 16가지, supply: 실제 네트워크로 594판 — 바이트까지 같음.
  - affected: 264건 같음(영향 범위 · 화면 분기 · 캐시 읽기/쓰기).
  - verify · red: 다섯 경우 ✓/✗ 줄 · 끝 코드 같음.
  - pipeline: 가짜 저장소에서 74단계(G1 잠금 · G2 커밋 · review · reopen · tidy · amend 등) 출력 · state.json · git 기록 같음.
- 합친 뒤 옛 `verify.sh --full --no-cache`와 새 `cargo xtask verify --full --no-cache`: 둘 다 끝 코드 0, ✓/✗ 99줄 판정 같음(안내 글만 다름).
- 옛 파일을 지운 뒤 이 윈도 PC에서 `cargo xtask verify --full` 통과(G2 통과, e2e 포함).
- 맥북: 첫 확인에서 `cargo test -p xtask`의 arch_check 4개가 떨어짐(맥 임시 폴더 `/var` ↔ `/private/var` 링크 때문에 상대 경로를 못 만듦) → 고침(커밋 `3396c67`) → 맥에서 `cargo test -p xtask` 모두 통과. 맥 `cargo xtask verify --full`은 이 기록을 쓰는 지금 돌고 있다.

### 3.4 남은 순서 (이것만 하면 끝)
1. 맥북 `cargo xtask verify --full` 통과 확인.
2. `harness-rust`를 main에 합치고 push(일반 push). 원격 임시 브랜치 `harness-rust` 지우기.
3. 맥북 저장소에서 `git pull` → 훅 확인(`git config core.hooksPath .githooks`) → `cargo xtask release-all 0.1.4`(새 하네스로 첫 릴리스).
4. 이 PC: `install.ps1`로 v0.1.4 설치 → `price-inha run --demo` 응답 확인.
5. 이 PC 정리: worktree `../price-inha-harness` 지우기, `target/` 정리.

## 4. 앞으로 할 것

### 4.1 사람이 해야 하는 것 (`status.md` 2장)
- H1 토스증권 키 등록: 새 cmd 창에서 `price-inha setup broker` → `price-inha doctor`. 키 값은 직접 입력(AI에게 붙여 넣지 않는다).
- H2 AI 연결, H3 텔레그램 토큰, H6 선택 키들.
- H4 리눅스 실기 확인(맥 · 윈도는 끝).
- H5 `flate2`(백업 gzip) 승인 여부.

### 4.2 정해 주어야 하는 것
- 윈도에서 끈 뒤 남는 손주 프로세스: 작업 객체(Job Object)로 정리하려면 새 의존(`windows-sys` 등) 승인이 필요하다.
- `status.md` 3장 D1~D4(지금은 추천안으로 운용).

### 4.3 코드로 할 수 있는 다음 차수 후보 (`backlog.md` "윈도 실기 이식")
- ai: 윈도 TERM 끝 코드 무시 · MSYS 프로세스 나무 끊김 · cli3 시간 여유.
- notify: 윈도 다중 프로세스 첫 켜짐 경합 · 키 파일 ACL.
- secrets: 윈도 ACL · "임시 파일이 남지 않는다" 확인을 플랫폼 공통으로.
- server: 윈도에서 안 보는 시험(특히 CLI 환경 허용 목록 — 보안 시험)을 `.cmd` 가짜로 옮기기, round7 드라이브 가정, 윈도 환경 넘기기 도우미 하나로, `UNREACHABLE_WATCH`, round18/wake 흔들림.
- 크레이트 안 주석에 남은 옛 스크립트 이름: `crates/server/src/update_check.rs:5`, `crates/server/tests/e2e/support/demo-server.mjs:83`, `crates/server/web/eslint.config.js:1,3`, `crates/server/web/playwright.config.mjs:1`, `crates/server/web/vite.config.ts:4`, 루트 `install.sh:56` — 다음 해당 모듈 차수에서 고친다(하네스 이전 차수는 크레이트를 고치지 않았다).
- 하네스 쪽: `xtask` 안 "옛 affected.py 의 …" 같은 이력 주석은 남겨 둠. e2e `setup-models.spec.ts:10`이 부하가 큰 전체 실행에서 한 번 떨어진 적이 있다(혼자 · 조용할 때는 통과) — 되풀이되면 server 차수로 본다.

## 5. 일하는 방식 (다음 요청을 위해)

윈도 · 맥 어디서 요청해도 같은 흐름으로 끝까지 가려면 요청에 아래를 적는다.

```
[목표] <무엇을>
[플랫폼] 윈도·맥 둘 다 같은 동작. 이 윈도 PC에서 작업하고, push 전에 맥북(Paseo)에서 cargo xtask verify --full 로 확인.
[허락] main push · red 태그 force push · v<판> 릴리스까지 해도 됨.
[결정] 갈림길은 추천안으로 진행하고 docs/dev/decisions.md 에 남김.
[끝 기준] 윈도 G2 통과 + 맥 verify 통과 + 릴리스 + 이 PC 재설치 뒤 서버 켜짐.
[정리] 끝나면 임시 파일 · 캐시 · worktree 정리(.pipeline/state.json 은 남김).
```

- 강제 push는 말로 허락해도 Claude Code 자동 권한 확인이 막는다. 필요하면 사용자가 직접 실행하거나, Claude Code 설정에 그 명령만 허용하는 규칙을 더한다.
- 맥용 묶음은 맥에서만 만든다. 릴리스 동안 맥북이 잠들지 않게 한다(전원 · `caffeinate -dimsu`) — 이번에 잠들어 몇 시간 멈췄다.
- Paseo: 집 맥북 serverId `srv_IA7kkRoMd5-6`, 저장소 `/Users/hwang-yeong-won/Desktop/yw-workspace/price-inha`.
