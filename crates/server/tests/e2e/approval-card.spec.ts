// 승인 카드 보강(server 50차 · C24): 폰 승인 카드에 보강 자리가 있다. 시연 서버에서 되는 것만 본다.
import { expect, test } from "./support/fixtures";

test("폰 승인 카드에 투표 수 · 한도 전 → 후 자리가 있다", async ({ page }) => {
  await page.goto("/phone/");
  await expect(page.locator('[data-card="approval"] [data-part="extras"]')).toHaveCount(1);
});
