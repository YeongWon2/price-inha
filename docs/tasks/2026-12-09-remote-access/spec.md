# 원격 이름과 윈도 자동 실행

> 사용자가 Tailscale Serve 주소로 다른 기기에서 들어오고, 윈도에서 자동 실행을 등록할 수 있게 돼요.

## 요구사항

- 서버가 https 프록시 뒤 원격 이름을 설정으로 받아 그 이름의 요청을 받아야 해요.
- 윈도 `service install`이 관리자 권한 없이 예약 작업을 만들어야 해요.

## 작업내용

### server

#### 원격 이름 설정

- `--remote-name mini.example.ts.net` 이나 `PRICE_INHA_REMOTE_NAME` 을 주면
  - Host 가 포트 없는 그 이름인 요청을 403 없이 받아요.
  - Origin `https://mini.example.ts.net` 의 쓰기 요청을 같은 출처로 받아요.
  - 그 이름으로 온 요청도 전달 헤더가 있으면 그 컴퓨터로 치지 않아요.
- 원격 이름을 주지 않으면
  - Host 가 그 이름인 요청은 지금처럼 403 이에요.
- 원격 이름에 포트 · 경로 · 빈칸이 들어 있으면
  - 설정을 읽지 못했다고 알리고 시작하지 않아요.
- `access-key` 를 원격 이름과 함께 부르면
  - 안내 글에 `https://mini.example.ts.net/` 주소가 들어가요.
- `service install` 에 원격 이름을 주면
  - 자동 실행 정의의 인자에 `--remote-name mini.example.ts.net` 이 들어가요.

#### 윈도 자동 실행 정의

- 윈도에서 예약 작업 정의를 쓰면
  - 파일은 BOM 있는 UTF-16 이고 선언도 `encoding="UTF-16"` 이에요.
  - 로그온 트리거와 실행 주체에 지금 사용자(예: `MINI\pat`)가 들어가요.
- 사용자 이름에 XML 특수 글자가 있으면
  - 이스케이프해서 넣어요.
- 이미 쓴 UTF-16 정의를 다시 읽으면
  - 가리키는 보관 폴더를 지금처럼 읽어요.

## 원본 동작 근거

- 원격 이름: OpenClaw 의 `gateway.remote` 처럼 프록시 뒤 이름을 설정으로 받아요. 관문의 동작(gate 10차 `remote_hosts`)은 이미 있고 설정 칸만 잇습니다.
- 윈도 예약 작업: 원본에 없음(가격인하의 서비스 등록, 결정 번호는 작업을 닫을 때 적어요).

## AI가 정한 것

- 이름은 하나만 받아요. 여러 기기는 같은 Tailscale 이름으로 들어오기 때문이에요.
- Tailscale Serve 는 443(포트 없는 주소)에 붙이는 것을 안내해요. 관문이 포트 없는 이름이나 이름:연 포트만 받기 때문이에요.
- 실측: schtasks 는 UTF-8 정의를 "(1,40) 인코딩을 전환할 수 없습니다"로 거부하고, UserId 가 없는 로그온 트리거는 "Access is denied" 로 거부했어요(2026-12-09, Windows 11).

## 기술 참고

- `GateConfig.remote_hosts` 를 빈 목록에서 설정의 원격 이름으로 바꿔요.
- `AccessKeyRequest.remote_name` 을 `None` 에서 설정의 원격 이름으로 바꿔요.
- `task_xml` 의 결과를 UTF-16 바이트로 쓰도록 정의 파일 쓰기를 바꿔요.
