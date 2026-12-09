# 원격 이름과 윈도 자동 실행 진행

> 전체 11개 중 11개 완료. 남은 일이 없어요.

## 남은 일

위에서부터 해요. 먼저 할 일이 생기면 위에 끼우고, 있던 일은 아래로 밀려요.

## 완료

- [x] 1-4 원격 이름 설정 › 원격 이름을 주지 않으면 › Host 가 그 이름인 요청은 지금처럼 403 이에요. (server)
  - 검사: `crates/server/tests/round79b.rs`
- [x] 1-1 원격 이름 설정 › `--remote-name mini.example.ts.net` 이나 `PRICE_INHA_REMOTE_NAME` 을 주면 › Host 가 포트 없는 그 이름인 요청을 403 없이 받아요. (server)
  - 검사: `crates/server/tests/round79.rs`
- [x] 1-2 원격 이름 설정 › `--remote-name mini.example.ts.net` 이나 `PRICE_INHA_REMOTE_NAME` 을 주면 › Origin `https://mini.example.ts.net` 의 쓰기 요청을 같은 출처로 받아요. (server)
  - 검사: `crates/server/tests/round79.rs`
- [x] 1-3 원격 이름 설정 › `--remote-name mini.example.ts.net` 이나 `PRICE_INHA_REMOTE_NAME` 을 주면 › 그 이름으로 온 요청도 전달 헤더가 있으면 그 컴퓨터로 치지 않아요. (server)
  - 검사: `crates/server/tests/round79.rs`
- [x] 1-5 원격 이름 설정 › 원격 이름에 포트 · 경로 · 빈칸이 들어 있으면 › 설정을 읽지 못했다고 알리고 시작하지 않아요. (server)
  - 검사: `crates/server/tests/round79.rs`
- [x] 1-6 원격 이름 설정 › `access-key` 를 원격 이름과 함께 부르면 › 안내 글에 `https://mini.example.ts.net/` 주소가 들어가요. (server)
  - 검사: `crates/server/tests/round79.rs`
- [x] 1-7 원격 이름 설정 › `service install` 에 원격 이름을 주면 › 자동 실행 정의의 인자에 `--remote-name mini.example.ts.net` 이 들어가요. (server)
  - 검사: `crates/server/tests/round79.rs`
- [x] 1-8 윈도 자동 실행 정의 › 윈도에서 예약 작업 정의를 쓰면 › 파일은 BOM 있는 UTF-16 이고 선언도 `encoding="UTF-16"` 이에요. (server)
  - 검사: `crates/server/tests/round79.rs`
- [x] 1-9 윈도 자동 실행 정의 › 윈도에서 예약 작업 정의를 쓰면 › 로그온 트리거와 실행 주체에 지금 사용자(예: `MINI\pat`)가 들어가요. (server)
  - 검사: `crates/server/tests/round79.rs`
- [x] 1-10 윈도 자동 실행 정의 › 사용자 이름에 XML 특수 글자가 있으면 › 이스케이프해서 넣어요. (server)
  - 검사: `crates/server/tests/round79.rs`
- [x] 1-11 윈도 자동 실행 정의 › 이미 쓴 UTF-16 정의를 다시 읽으면 › 가리키는 보관 폴더를 지금처럼 읽어요. (server)
  - 검사: `crates/server/tests/round79.rs`

## 확인요청에 남길 것

## 약속과 결정
