# 남은 일 목록 (2026-11-24 조정자, 사용자 "남은 일 한 개도 없이")

모듈 지시서마다 흩어진 "다음 차수 후보 · 검토 참고"를 한곳에 모은 표다. 처리하면 줄 끝에 `→ 처리: <모듈> <차수>`를 단다.
근거 줄 번호는 모을 때의 것이다.

## 진행 기록 (2026-11-27 — 결정 29~31 · 윈도 · v0.1.0)
- [ ] 보관 파일이 무압축 `.jsonl`(gzip 크레이트 없음 — 새 의존성 승인이 필요). 백업이 매번 보관 파일 전체를 담는다(늘어남). — 남음(결정 33 미룸(규칙 파일에 flate2를 사람이 더하면 되살림))
- [ ] 윈도 실기 확인(이 맥에서는 실행 파일을 돌려 볼 수 없음 · pwsh 없음), 인텔 맥 · 리눅스 묶음(그 컴퓨터에서 `cargo xtask release`). — 남음(맥 2 · 윈도 · 리눅스 2 묶음은 교차 빌드로 만듦 — 윈도 · 리눅스 실기 확인은 아직)

## 윈도 실기 이식 (2026-12-05 — 결정 37 · notify 7차 · secrets 11차 · ai 12차 · backup 8차 · server 50차)
- [x] 윈도 실기 확인: 하네스(자체 시험 123개)와 20개 모듈 시험이 윈도 11에서 돈다. 서버가 윈도에서 켜지지 않던 것(notify vapid 폴더 잠금)을 고침. → 처리: notify 7차 · server 50차
- [ ] 윈도에서 거둔 뒤 남는 손주 프로세스: 프로세스 나무를 통째로 끝내려면 작업 객체(Job Object)가 필요 — 새 의존(windows-sys 등) 승인이 필요. — 남음(사람 결정)
- [ ] ai: `sent_even_if_refused`가 윈도 TERM의 끝 코드를 무시한다 · MSYS에서 띄운 프로세스는 윈도 프로세스 나무에서 끊긴다 · 윈도 cli3 시간 여유가 좁다.
- [ ] notify: 윈도에서 여러 프로세스가 동시에 처음 켜질 때의 경합(프로세스 안 Mutex만 있음) · 윈도 키 파일 ACL.
- [ ] secrets: 윈도 ACL(0600 대응 없음) · `cfg(unix)` 시험 안에 묶인 "임시 파일이 남지 않는다" 확인을 플랫폼 공통으로 나누기.
- [ ] server: 윈도에서 보지 않는 시험(round6 CLI 고르기 · 환경 허용 목록(E38 · N8 · V46, 보안 시험) · round7 · 8 꺼질 때 CLI 자식 정리 · round39 끄기 신호)을 `.cmd` 가짜로 옮기기 · round7 `relative_from_cwd`가 TEMP와 작업 폴더를 같은 드라이브로 가정 · 시험의 윈도 환경 넘기기 목록 5곳을 도우미 하나로 · `UNREACHABLE_WATCH` 6초 · round18/wake 흔들림 지켜보기.
- [x] `install.ps1`을 파일로 내려받아 Windows PowerShell 5.1에서 돌리면 문법 오류(BOM 없는 UTF-8을 ANSI로 읽음) — 지금은 `irm … | iex`로 우회. → 처리: UTF-8 BOM을 붙임(PS 5.1 구문 오류 9 → 0)
- [x] 하네스(Python · bash)를 Rust(xtask)로 옮길지 검토 — 사용자 질문(2026-12-05), 배포 뒤로 미룸. → 처리: 결정 38 (`cargo xtask <명령>`, 옛 `scripts/` 지움)
- [ ] 크레이트 안 주석에 남은 옛 하네스 이름(`scripts/…`): `crates/server/src/update_check.rs:5` · `crates/server/tests/e2e/support/demo-server.mjs:83` · `crates/server/web/eslint.config.js:1,3` · `crates/server/web/playwright.config.mjs:1` · `crates/server/web/vite.config.ts:4` · 루트 `install.sh:56` — 다음 server 차수에서(결정 38 차수는 크레이트를 고치지 않음).
- [ ] e2e `crates/server/tests/e2e/setup-models.spec.ts:10`이 부하 큰 전체 실행에서 한 번 떨어짐(혼자 · 조용할 때 통과) — 되풀이되면 server 차수로.
