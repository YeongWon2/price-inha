# backup 모듈 (T19)

크레이트 `pi-backup`, 폴더 `crates/backup/`. 구성 요소 A14. `pi-store`(11차의 스냅샷 API · `mark_restored`)와 `pi-secrets`(6차의 바이트 검사 · GitHub 토큰)를 쓴다.
근거: `dev.md` D7 · C13 · E15 · E39 · N8 · V48 · V49 · V51 · V50, `spec.md` F9, `principles.md` P22.

## 원본 동작 근거

- SQLite 백업 API(WAL · SHM 빼기), manifest와 검증(경로 탈출 · 빠진 것 · 온전함), 깨지면 아무것도 쓰지 않음, 보존 일 7 · 주 4 · 월 12, 올리기 순서, 빈 폴더에만 되살리기: `docs/research/triggers-approval-memory-deep.md` 6.1 · 6.2 · 6.3, `docs/research/hermes-agent.md` 7.1 · 7.5, `docs/research/deskrpg.md` 5-1 · 5-2.
- 의도해서 다름: age 암호화와 비밀 빼기(D7 · `docs/research/remote-access-security.md` 6.3), 되살린 뒤 멈춘 상태(F9).

## 만드는 것 (1차)

1. 스냅샷을 임시 폴더에 뜬다.
2. manifest(판 번호 · 파일 · SHA-256)를 만든다.
3. 등록된 비밀 값(그대로 · URL · Base64)이 들어 있으면 올리지 않는다(E39). 키 파일은 처음부터 대상이 아니다.
4. age 수신자 공개키로 암호화한다.
5. GitHub contents API로 올린다(기본 주소는 인자) → 크기를 확인한다 → 임시 파일을 지운다. 비공개 저장소 이름과 fine-grained 토큰은 사용자가 화면에서 등록한다(결정 2026-11-16 23번).
6. 보존 규칙을 적용한다(로컬과 원격 같게 7 · 4 · 12).
7. 실패하면 기록하고, 다음 마감에 다시 하고, 알림 요구를 낸다(E15).
8. 되살리기(V51)
   - 빈 폴더에만 한다.
   - 쓰기 전에 검증한다.
   - 비밀키 identity는 인자로만 받고 남기지 않는다.
   - 끝나면 `mark_restored`를 불러 팀을 멈추고 기다리던 승인을 만료한다.
9. 마지막 성공 시각을 기록한다.

## 하지 않는 것

일정(trigger), 키 다시 등록 화면(server), git CLI.

## 테스트 주의

GitHub는 로컬 가짜 서버로만 한다. age 키는 테스트 안에서 만든다. 시험용 키 글자를 DB에 일부러 넣어 거부되는지 본다(V49 · E39).

## 필수 번호

D7 C13 E15 E39 N8 V48 V49 V51 P22

## 1차 검토 참고 (다음 차수 후보)
- 끝남: sqlite.rs is_sound가 평문 스냅샷 사본을 설정한 temp_root가 아니라 시스템 임시 폴더에 쓴다(0700 · drop 때 지움이라 fail-o… — 커밋 —(red) · —(green) · 전문: `git show 1a73576:docs/dev/modules/backup.md`

## 2차 작업 (1차 검토 참고에서)
- 끝남: sqlite.rs is_sound의 평문 스냅샷 사본은 설정한 temp_root 안(0700)에 두고 끝나면 지운다. 시험: 검증 중에도 시스템 임시 폴더에 파… — 커밋 d0b11a1(red) · 98b892e(green) · 전문: `git show 1a73576:docs/dev/modules/backup.md`

## 3차 작업 (후보 일괄 처리)
- 끝남: 되살리기에도 임시 폴더를 넘긴다: restore_in(암호문, identity, 대상, temp_root, 시각). 검증 사본은 temp_root 안(0700)… — 커밋 4f465b0(red) · 53df1f7(green) · 전문: `git show 1a73576:docs/dev/modules/backup.md`

## 4차 작업 (마무리)
- 끝남: GitHub 토큰 확인 함수 verify_token(api_base, &SecretString) -> Result<(), VerifyFailure>(공개). G… — 커밋 f278a84(red) · 022572e(green) · 전문: `git show 1a73576:docs/dev/modules/backup.md`

## 5차 작업 (2026-11-27 조정자, 결정 31 — 사용자 "경량화 작업도 해야 해")
- 끝남: 동작 잠금 차수다. 별도 작업 폴더(결정 28 방식)에서 red → green으로 만든 것을 main에 합쳤고, 이 차수는 합친 구현에서 시험이 모두 통과하는지… — 커밋 f967e37(red) · —(green) · 전문: `git show 1a73576:docs/dev/modules/backup.md`

## 6차 작업 (2026-11-27 조정자, 백로그 P — 사용자 "백로그 다 실행해" · "남은 것들만 다 실행해 key 제외하고")
- 끝남: 동작 잠금 차수다. 별도 작업 폴더(결정 28 방식)에서 red → green으로 만든 것을 main에 합쳤고, 이 차수는 합친 구현에서 시험이 모두 통과하는지… — 커밋 43398b6(red) · c1c5508(green) · 전문: `git show aa0b083:docs/dev/modules/backup.md`

## 7차 작업 (2026-11-28 조정자, 백로그 U — 사용자 "다 처리해")

동작 잠금 차수다. 별도 작업 폴더(결정 28 방식)에서 red → green으로 만든 것을 main에 합쳤고, 이 차수는 합친 구현에서 시험이 모두 통과하는지 보고 잠근다.

1. **상태만 읽기**: `pi_backup::read_status` — 백업기 없이 읽기 전용 저장소로 마지막 백업 상태를 읽는다(doctor가 쓴다).

- 원본 동작 근거: 지시서 그대로.
- 시험으로 확인할 것: `tests/read_status.rs`가 합친 구현에서 통과하고, 기존 시험도 모두 통과한다.

### 대조

| 시험 · 문서 경로 | 판정 | 근거 |
|---|---|---|
| 새 시험 `tests/read_status.rs` | 유지 | 작업 폴더에서 red 커밋으로 먼저 쓰고 green 커밋으로 통과 |
| 그 밖의 backup 시험 | 유지 | 동작이 바뀌지 않는다 |

## 8차 작업 (2026-12-05 조정자, 윈도 실기 — 결정 37)

윈도 PC에서 backup 시험이 컴파일되지 않는다.

1. `tests/suite/temp_root.rs` · `tests/suite/restore_temp_root.rs`가 `std::os::unix::fs::PermissionsExt`로 쓸 수 없는 폴더(0555)를 만들어 "임시 폴더를 만들 수 없을 때"를 본다. 윈도에서 같은 상황(쓸 수 없는 임시 뿌리)을 만드는 준비로 같은 기대를 보게 하거나, 만들 수 없으면 `#[cfg(unix)]`로 두고 보고한다.

- 원본 동작 근거: 원본에 없음(플랫폼 이식 — 같은 동작을 윈도에서도, 결정 37).
- 공통 원칙: 맥 · 리눅스 동작과 시험의 기대는 바꾸지 않는다. 시험은 윈도에서도 컴파일 · clippy(테스트, `-D warnings`) · 실행이 통과한다. Unix에만 있는 장치(권한 비트 · 프로세스 그룹 · 신호 · `/bin/sh`)를 보는 시험은, 윈도에도 같은 결과를 내는 동작이 있으면 윈도용 준비로 같은 기대를 보게 하고, 윈도에 그 동작이 없으면 `#[cfg(unix)]`로 두되 윈도에서 그 자리의 동작이 무엇인지 보고에 적는다. 윈도에서 같은 동작을 만들려면 새 바깥 의존이 필요하면 더하지 말고 멈춰 보고한다.
- 시험으로 확인할 것: 윈도 PC에서 이 모듈의 `cargo test` · clippy(테스트)가 통과하고, 맥 · 리눅스 시험 기대는 그대로다.
- 하지 않는 것: 다른 크레이트, 새 바깥 의존.

### 대조

| 시험 · 문서 경로 | 판정 | 근거 |
|---|---|---|
| `crates/backup/tests/suite/temp_root.rs::검증_중에도_시스템_임시_폴더에_평문_사본을_만들지_않는다` | 고침 | 지시서 8차 1번 — 준비만 고친다. 윈도의 시스템 임시 폴더는 `TMPDIR`가 아니라 `TMP` → `TEMP` 순으로 정해지므로, 윈도 준비는 `TMP` · `TEMP`를 아무것도 만들 수 없는 경로(예: 폴더가 아닌 파일 경로)로 주면 같은 상황을 시험 준비만으로 만들 수 있다. 기대(자식 통과 · 막힌 곳에 아무것도 없음)는 그대로. 구현은 `tempdir_in(temp_root)`로 플랫폼과 무관하게 넘겨받은 폴더만 써서 윈도 동작이 빠진 곳이 보이지 않는다 |
| `crates/backup/tests/suite/temp_root.rs::쓰기_막힌_임시_폴더에서_올리기_자식` | 유지 | 자식 쪽은 플랫폼 장치를 쓰지 않는다 |
| `crates/backup/tests/suite/restore_temp_root.rs::되살리기_검증_중에도_시스템_임시_폴더에_평문_사본을_만들지_않는다` | 고침 | 지시서 8차 1번 — 위와 같은 까닭 · 같은 준비(`restore_in`도 `tempdir_in`으로 넘겨받은 폴더만 쓴다). 기대는 그대로 |
| `crates/backup/tests/suite/restore_temp_root.rs::쓰기_막힌_임시_폴더에서_되살리기_자식` | 유지 | 자식 쪽은 플랫폼 장치를 쓰지 않는다 |
| `crates/backup/tests/suite/archive.rs` · `config_files.rs`의 0600 확인 | 유지 | 이미 `#[cfg(unix)]` 안에 있어 윈도에서도 컴파일된다. 윈도에는 권한 비트가 없어 구현(`restore.rs`)도 0600을 유닉스에서만 건다 — 같은 자리의 윈도 동작은 파일이 기본 ACL을 받는 것 |
| 그 밖의 backup 시험(`tests/read_status.rs`, `tests/suite/`의 나머지, `src/` 안 단위 시험) | 유지 | 유닉스 전용 장치를 쓰지 않는다. 이번 차수와 무관 |
| `docs/dev/modules/backup.md` 2차 · 3차 `temp_root` 규칙(P22 · E39 · V51) | 유지 | 결정 37 — 맥 · 리눅스 동작과 기대는 바꾸지 않는다 |
