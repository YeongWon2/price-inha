# 템플릿 값 저장 결과 형을 서버로 진행

> 전체 7개 중 7개 완료. 남은 일이 없어요.

## 남은 일

위에서부터 해요. 먼저 할 일이 생기면 위에 끼우고, 있던 일은 아래로 밀려요.

## 완료

- [x] 1-1 템플릿 값 저장 (POST /api/templates/adjust) › 값을 읽을 수 없거나 모르는 칸이면 › 거절 까닭과 "값을 읽을 수 없어 저장하지 않았어요" 안내 글이 실려요. (server)
  - 검사: `crates/server/tests/round87.rs`
- [x] 1-2 템플릿 값 저장 (POST /api/templates/adjust) › 그 번호의 템플릿이 없으면 › 거절 까닭과 템플릿을 찾지 못했다는 안내 글이 실려요. (server)
  - 검사: `crates/server/tests/round87.rs`
- [x] 1-3 템플릿 값 저장 (POST /api/templates/adjust) › 잠긴 템플릿이면 › 거절 까닭과 승인을 거쳐야 바꿀 수 있다는 안내 글이 실려요. (server)
  - 검사: `crates/server/tests/round87.rs`
- [x] 1-4 템플릿 값 저장 (POST /api/templates/adjust) › 상한을 넘으면 › 거절 까닭, 어긴 칸 이름들, 상한 안으로 맞추라는 안내 글이 실려요. (server)
  - 검사: `crates/server/tests/round87.rs`
- [x] 1-5 화면 형 파일 (web/src/api/types.gen.ts) › 서버 응답 형과 커밋된 화면 형 파일이 다르면 › 시험이 실패하고 다시 만드는 명령을 알려 줘요. (server)
  - 검사: `crates/server/tests/round87.rs`
- [x] 1-6 템플릿 화면 값 저장 (/templates/) › 값 저장이 거절되면 › 서버가 보낸 안내 글이 그대로 보여요. (server)
  - 검사: `crates/server/tests/web/templates-save-server-values.test.ts`
- [x] 1-7 템플릿 화면 값 저장 (/templates/) › 값 저장이 거절됐는데 서버 안내 글이 없으면 › "저장하지 못했어요. 잠시 뒤 다시 시도해 주세요."가 보여요. (server)
  - 검사: `crates/server/tests/web/templates-save-server-values.test.ts`

## 확인요청에 남길 것

## 약속과 결정
