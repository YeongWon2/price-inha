# 발표용 시연 시나리오 (결정 45)

키 없이 도는 시연 서버(`price-inha demo`)를 시나리오마다 새로 띄우고, **설정 화면부터 끝까지** 브라우저로 몰며 영상으로 남겨요.
가짜 시세 · 가짜 AI · 모의계좌만 쓰고 바깥으로 나가는 요청은 없어요.

## 돌리기

```sh
cargo build --release -p price-inha          # 실행 파일
(cd crates/server/web && npm ci)             # playwright-core 를 여기서 빌려 써요(새 의존성 없음)
node tools/demo/run.mjs                      # 여섯 개 모두, 세 개씩 함께
node tools/demo/run.mjs --only 03,05 --out ~/시연영상
```

| 옵션 | 뜻 | 기본 |
|---|---|---|
| `--only 01,04` | 앞 번호로 고르기 | 모두 |
| `--out <폴더>` | 영상 · 결과를 둘 곳 | `target/demo-videos` |
| `--chrome <실행 파일>` (`PI_DEMO_CHROME`) | 쓸 크롬 | Playwright 기본 크롬 |
| `--jobs <수>` | 함께 돌릴 시나리오 수 | 3 |
| `--day-minutes <수>` | 시연 하루 길이(8분 이상) | 20 |
| `--date <YYYY-MM-DD>` | 시연 날짜. 가짜 시세는 날짜로 정해져서 고정하면 매번 같은 흐름이 나와요. `today`면 오늘 날짜 | 2026-12-23 (장중에 팔고 마감 뒤 복기까지 나오는 날) |

- 결과: `<시나리오>.mp4`(ffmpeg 가 없으면 `.webm`), `결과.md`, `결과.json`. 단계마다 통과 · 막힘 · 건너뜀이 남아요.
- 영상 녹화에는 Playwright 의 ffmpeg 가 필요해요. 없다는 안내가 나오면 `npx playwright install ffmpeg`(crates/server/web 에서)를 하거나,
  `PLAYWRIGHT_BROWSERS_PATH` 아래 `ffmpeg-<번호>/ffmpeg-linux`로 시스템 ffmpeg 를 이어 두면 돼요.
- 기다리는 구간(첫 공시 · 체결 · 승인 · 복기)은 영상에서 16배로 빨리 감아요(ffmpeg 가 있을 때). 실제로는 시나리오 하나에 2~20분쯤 걸려요(06번이 가장 길어요).

## 시나리오

| 번호 | 보여 주는 것 |
|---|---|
| 01 처음 켜서 둘러보기 | 설정 → 키 → 템플릿 → 사무실(카메라 · 범례) → 첫 공시와 팀 논의 → 규칙 |
| 02 공시에서 체결까지 | 설정 → 사무실 논의 → 계좌에 모의 체결 → 히스토리의 매매 근거 |
| 03 승인 요청 | 설정 → 자동 주문 금액 한도 1%로 낮춤 → 승인 카드 → 승인 → 폰 화면 |
| 04 팀에게 말 걸기 | 설정 → @리스크 질문과 답 → 공지와 담당 여섯의 확인 → 전략 1:1 부르기 |
| 05 전체 정지 | 설정 → 계좌 → 전체 정지(확인 창) → 사무실 → 사람이 다시 시작 |
| 06 마감 뒤 복기 | 설정(하루 20분) → 장 마감과 복기 → 히스토리 · 결정 메모 → 폰 하루 정리 |

모든 시나리오는 `scenarios/common.mjs`의 같은 설정 단계(설정 → 키 → 템플릿)로 시작해요.
새 시나리오는 `scenarios/NN-이름.mjs`에 `{ id, title, steps: [...setupSteps, { name, caption, run(ctx) }] }`로 더해요.
