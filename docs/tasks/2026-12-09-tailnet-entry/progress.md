# Tailscale 기기는 접속 키 없이 진행

> 전체 11개 중 11개 완료. 남은 일이 없어요.

## 남은 일

위에서부터 해요. 먼저 할 일이 생기면 위에 끼우고, 있던 일은 아래로 밀려요.

## 완료

- [x] 1-1 원격 이름으로 온 요청 › Tailscale 사용자 표시가 하나 있는 요청이면 › 접속 키 없이 화면 주소(`/`)가 열려요. (gate)
  - 검사: `crates/gate/tests/round12.rs`
- [x] 1-2 원격 이름으로 온 요청 › Tailscale 사용자 표시가 하나 있는 요청이면 › 접속 키 없이 API 읽기가 돼요. (gate)
  - 검사: `crates/gate/tests/round12.rs`
- [x] 1-3 원격 이름으로 온 요청 › Tailscale 사용자 표시가 하나 있는 요청이면 › 같은 출처의 API 쓰기도 접속 키 없이 돼요. (gate)
  - 검사: `crates/gate/tests/round12.rs`
- [x] 1-4 원격 이름으로 온 요청 › Tailscale 사용자 표시가 하나 있는 요청이면 › 실시간 연결(웹소켓)도 접속 키 없이 열려요. (gate)
  - 검사: `crates/gate/tests/round12.rs`
- [x] 1-5 원격 이름으로 온 요청 › Tailscale 사용자 표시가 하나 있는 요청이면 › 접속 키 만들기는 지금처럼 403 으로 막혀요. (gate)
  - 검사: `crates/gate/tests/round12.rs`
- [x] 1-6 원격 이름으로 온 요청 › Tailscale 사용자 표시가 하나 있는 요청이면 › 접속 기록에 들어옴이 그 Tailscale 로그인 이름으로 남아요. (gate)
  - 검사: `crates/gate/tests/round12.rs`
- [x] 1-7 원격 이름으로 온 요청 › Tailscale 사용자 표시가 없으면 › 지금처럼 401 "접속 키로 들어와야 합니다" 가 와요. (gate)
  - 검사: `crates/gate/tests/round12b.rs`
- [x] 1-8 원격 이름으로 온 요청 › Tailscale 사용자 표시가 비었거나 둘 이상이면 › 지금처럼 401 "접속 키로 들어와야 합니다" 가 와요. (gate)
  - 검사: `crates/gate/tests/round12b.rs`
- [x] 1-9 원격 이름으로 온 요청 › 다른 출처(Origin)에서 쓰기를 보내면 › 사용자 표시가 있어도 지금처럼 403 으로 막혀요. (gate)
  - 검사: `crates/gate/tests/round12.rs`
- [x] 1-10 원격 이름이 아닌 요청 › 원격 이름을 주지 않았는데 사용자 표시가 있는 바깥 요청이면 › 지금처럼 401 "접속 키로 들어와야 합니다" 가 와요. (gate)
  - 검사: `crates/gate/tests/round12b.rs`
- [x] 1-11 원격 이름이 아닌 요청 › 상대 주소가 그 컴퓨터가 아닌데 사용자 표시가 있으면 › 지금처럼 401 "접속 키로 들어와야 합니다" 가 와요. (gate)
  - 검사: `crates/gate/tests/round12b.rs`

## 확인요청에 남길 것

## 약속과 결정

- 2026-12-09 2026-12-09 (사용자 "테일스케일로 만들어진 링크만 접속가능 테일스케일 접속기기만 가능", "ㄱㄱ") 제품 원칙 R13 · P17에 예외를 둠: 원격 이름으로 Tailscale serve 를 거쳐 온 tailnet 사용자 요청(그 컴퓨터 상대 + 원격 이름 Host + Tailscale-User-Login 하나)은 접속 키 없이 들임. Funnel · 다른 프록시 요청은 그대로 키를 요구하고, 그 컴퓨터 전용 기능은 계속 막음
