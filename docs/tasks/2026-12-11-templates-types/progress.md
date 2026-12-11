# 템플릿 응답의 형과 단추 판정을 서버로 진행

> 전체 12개 중 12개 완료. 남은 일이 없어요.

## 남은 일

위에서부터 해요. 먼저 할 일이 생기면 위에 끼우고, 있던 일은 아래로 밀려요.

## 완료

- [x] 1-1 템플릿 읽기 (GET /api/templates/current) › 칸마다 이 화면에서 값을 보낼 수 있는지 실려요. (server)
  - 검사: `crates/server/tests/round84.rs`
- [x] 1-2 템플릿 읽기 (GET /api/templates/current) › 칸마다 이 화면에서 값을 보낼 수 있는지 실려요. › 위험 한도 일곱 칸은 값을 보낼 수 있는 칸으로 실려요. (server)
  - 검사: `crates/server/tests/round84.rs`
- [x] 1-3 템플릿 읽기 (GET /api/templates/current) › 칸마다 이 화면에서 값을 보낼 수 있는지 실려요. › 그 밖의 칸은 보기만 하는 칸으로 실려요. (server)
  - 검사: `crates/server/tests/round84.rs`
- [x] 1-4 템플릿 읽기 (GET /api/templates/current) › 승격대기이고 기다리는 승격 승인 번호가 있으면 › 실전 운용을 시작할 수 있다고 실려요. (server)
  - 검사: `crates/server/tests/round84.rs`
- [x] 1-5 템플릿 읽기 (GET /api/templates/current) › 승격대기가 아니거나 승인 번호가 없으면 › 실전 운용을 시작할 수 없다고 실려요. (server)
  - 검사: `crates/server/tests/round84.rs`
- [x] 1-6 템플릿 읽기 (GET /api/templates/current) › 실전중이면 › 멈출 수 있다고 실려요. (server)
  - 검사: `crates/server/tests/round84.rs`
- [x] 1-7 템플릿 읽기 (GET /api/templates/current) › 실전중이 아니면 › 멈출 수 없다고 실려요. (server)
  - 검사: `crates/server/tests/round84.rs`
- [x] 1-8 화면 형 파일 (web/src/api/types.gen.ts) › 서버 응답 형과 커밋된 화면 형 파일이 다르면 › 시험이 실패하고 다시 만드는 명령을 알려 줘요. (server)
  - 검사: `crates/server/tests/round84.rs`
- [x] 1-9 템플릿 화면 (/templates/) › 서버가 값을 보낼 수 있다고 한 칸만 위험 한도 묶음에 입력 칸으로 보여요. (server)
  - 검사: `crates/server/tests/web/template-server-values.test.ts`
- [x] 1-10 템플릿 화면 (/templates/) › 서버가 보기만 한다고 한 칸은 운용 방식 묶음에 보기만으로 보여요. (server)
  - 검사: `crates/server/tests/web/template-server-values.test.ts`
- [x] 1-11 템플릿 화면 (/templates/) › 서버가 실전 운용을 시작할 수 있다고 하면 "실전 운용 시작"을 누를 수 있어요. (server)
  - 검사: `crates/server/tests/web/template-server-values.test.ts`
- [x] 1-12 템플릿 화면 (/templates/) › 서버가 멈출 수 있다고 하면 "멈추기" 단추가 보여요. (server)
  - 검사: `crates/server/tests/web/template-server-values.test.ts`

## 확인요청에 남길 것

## 약속과 결정
