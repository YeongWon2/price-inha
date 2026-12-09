# 윈도 서비스는 창 없이 진행

> 전체 6개 중 6개 완료. 남은 일이 없어요.

## 남은 일

위에서부터 해요. 먼저 할 일이 생기면 위에 끼우고, 있던 일은 아래로 밀려요.

## 완료

- [x] 1-1 윈도 예약 작업 정의 (`service install`) › 윈도에 서비스를 등록하면 › 정의의 실행 프로그램이 Windows 의 `conhost.exe` 이고, 인자가 `--headless` 로 시작해요. (server)
  - 검사: `crates/server/tests/round80.rs`
- [x] 1-2 윈도 예약 작업 정의 (`service install`) › 윈도에 서비스를 등록하면 › 인자의 `--headless` 뒤에 price-inha 실행 파일 경로와 `run --home` 과 보관 폴더가 이어져요. (server)
  - 검사: `crates/server/tests/round80.rs`
- [x] 1-3 윈도 예약 작업 정의 (`service install`) › 등록한 정의를 다시 읽으면 › 지금처럼 정의에서 보관 폴더를 읽어요. (server)
  - 검사: `crates/server/tests/round80b.rs`
- [x] 1-4 윈도 서비스 멈추기 · 다시 띄우기 · 지우기 › `service stop` 을 하면 › 예약 작업을 끝낸 뒤, 이 보관 폴더로 도는 서버 프로세스를 끝내는 명령을 불러요. (server)
  - 검사: `crates/server/tests/round80.rs`
- [x] 1-5 윈도 서비스 멈추기 · 다시 띄우기 · 지우기 › `service restart` 를 하면 › 예약 작업 끝내기 → 서버 프로세스 끝내기 → 예약 작업 띄우기 순서로 불러요. (server)
  - 검사: `crates/server/tests/round80.rs`
- [x] 1-6 윈도 서비스 멈추기 · 다시 띄우기 · 지우기 › `service uninstall` 을 하면 › 예약 작업을 지우기 전에 서버 프로세스를 끝내는 명령을 불러요. (server)
  - 검사: `crates/server/tests/round80.rs`

## 확인요청에 남길 것

## 약속과 결정

- 2026-12-09 2026-12-09 (사용자 "쉘이 안뜨게설정해줘", "ㄱㄱ") 윈도 예약 작업은 conhost.exe --headless 로 서버를 감싸 띄워 콘솔 창을 없앰. schtasks /End 는 conhost 만 끝내므로 stop · restart · uninstall 이 같은 보관 폴더의 run 프로세스를 PowerShell 로 끝냄. round16 의 옛 기대(실행 프로그램 = price-inha.exe, stop 은 명령 하나)는 사용자 허락("2번 고쳐줘")으로 고침
