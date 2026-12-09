# 체험판은 가짜 키가 이미 등록된 채로 진행

> 전체 9개 중 9개 완료. 남은 일이 없어요.

## 남은 일

위에서부터 해요. 먼저 할 일이 생기면 위에 끼우고, 있던 일은 아래로 밀려요.

## 완료

- [x] 1-1 체험판 설정 상태 (`/api/setup`) › 체험판에서 설정 상태를 읽으면 › 상태가 시작됨이고 빠진 필수 항목이 없어요. (server)
  - 검사: `crates/server/tests/round81.rs`
- [x] 1-2 체험판 설정 상태 (`/api/setup`) › 체험판에서 설정 상태를 읽으면 › 증권사 키 · AI 연결 · 바깥 키가 모두 등록됨이에요. (server)
  - 검사: `crates/server/tests/round81.rs`
- [x] 1-3 체험판 설정 상태 (`/api/setup`) › 체험판에서 설정 상태를 읽으면 › 지켜볼 종목이 등록됨이에요. (server)
  - 검사: `crates/server/tests/round81.rs`
- [x] 1-4 체험판 설정 상태 (`/api/setup`) › 체험판의 진단(`/api/setup/doctor`)을 읽으면 › 키 등록 항목이 문제 없음이에요. (server)
  - 검사: `crates/server/tests/round81.rs`
- [x] 1-5 체험판 키 바꾸기 막기 › 체험판에서 증권사 키 · 바깥 키를 등록하려 하면 › 체험판은 키를 바꿀 수 없다는 글과 함께 거절돼요. (server)
  - 검사: `crates/server/tests/round81.rs`
- [x] 1-6 체험판 키 바꾸기 막기 › 체험판에서 AI 연결을 바꾸려 하면 › 체험판은 키를 바꿀 수 없다는 글과 함께 거절돼요. (server)
  - 검사: `crates/server/tests/round81.rs`
- [x] 1-7 체험판 키 바꾸기 막기 › 체험판에서 키 등록을 거절하면 › 보관 폴더에 키 파일이 생기지 않아요. (server)
  - 검사: `crates/server/tests/round81.rs`
- [x] 1-8 실제판은 그대로 › 실제판에서 키가 없을 때 설정 상태를 읽으면 › 지금처럼 빠진 필수 항목에 증권사 키가 있어요. (server)
  - 검사: `crates/server/tests/round81b.rs`
- [x] 1-9 설정 화면 (/) › 체험판의 설정 화면을 그리면 › 키마다 "체험판 가짜 키로 등록됨"이 보이고 키를 넣는 칸과 등록 버튼이 없어요. (server)
  - 검사: `crates/server/tests/web/setup-trial-keys.test.ts`

## 확인요청에 남길 것

## 약속과 결정
