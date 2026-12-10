// 계좌 화면의 전체 정지(server 40차 1 · 2번, 결정 25): 시연 서버에서 "전체 정지"를 누르고 확인하면 상태가 전체 정지로
// 보이고 정지 단추 대신 "다시 시작"이 나타난다. 지킴이(support/fixtures.ts)가 화면 오류와 바깥 요청이 없음을 함께 본다.
//
// 시연 서버는 하나를 여러 시험이 함께 쓰고 차례대로(이름 차례) 돈다. 이 파일은 팀을 전체 정지로 두므로 이름이 가장
// 뒤에 오게 둔다. 시연 모드에는 증권사 · AI 키가 없어 "다시 시작"은 지금 규칙대로 거절된다(키를 먼저 등록하라는
// 안내, E9) — 그래서 다시 시작을 눌러 돌아오는 흐름은 이 시험에 넣지 않는다.
import { expect, test } from "./support/fixtures";

test("계좌 화면에서 전체 정지를 누르고 확인하면 전체 정지로 보이고 '다시 시작'이 나타난다", async ({ page }) => {
  await page.goto("/account/");
  const card = page.locator('[data-role="team"]');
  await expect(card).toBeVisible();
  const stop = card.locator('button[data-action="stop"]');
  await expect(stop).toBeVisible();
  await expect(page.locator('button[data-action="restart"]')).toHaveCount(0);

  // (작업 2026-12-10-ui-principles) 브라우저 기본 창 대신 화면 안 확인 창 [닫기][전체 정지]로 묻는다.
  await stop.click();
  const dialog = page.locator('[role="dialog"][data-role="confirm"]');
  await expect(dialog).toBeVisible();
  await expect(dialog).toContainText("새 주문이 모두 막혀요");
  const sent = page.waitForResponse((r) => r.url().endsWith("/api/team/stop") && r.request().method() === "POST");
  await dialog.locator('button[data-answer="confirm"]').click();
  expect((await sent).status()).toBe(200);
  await expect(dialog).toHaveCount(0);

  await expect(page.locator('[data-role="team-state"]')).toContainText("전체 정지");
  await expect(page.locator('[data-role="stop-result"]')).toContainText("전체 정지했어요");
  // server 41차 고침(대조 표 "고침", 지시서 41차 7번): 내가 정지한 글 하나만 보이고 최대 손실 글은 보이지 않는다.
  await expect(card).toContainText("내가 전체 정지를 눌렀어요");
  await expect(card).not.toContainText("최대 손실 한도에 닿아");
  await expect(page.locator('button[data-action="restart"]')).toBeVisible();
  await expect(page.locator('button[data-action="stop"]')).toHaveCount(0);

  await page.reload();
  await expect(page.locator('[data-role="team-state"]')).toContainText("전체 정지");
  await expect(page.locator('[data-role="team"]')).toContainText("내가 전체 정지를 눌렀어요");
  await expect(page.locator('button[data-action="restart"]')).toBeVisible();
});
