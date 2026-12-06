// 근거 카드 보강(server 50차 · C23): 시연 서버에서 되는 것만 본다 — 사무실에 근거 패널이 숨은 채 붙어 있고,
// 없는 매매의 근거는 404다. API를 화면과 같은 세션으로 부르므로 세션을 얻은 뒤 부른다(2026-12-07 basis-e2e-session).
import { expect, openWithSession, test } from "./support/fixtures";

test("사무실에 근거 패널이 숨은 채 붙어 있고 없는 매매의 근거는 404다", async ({ page }) => {
  await openWithSession(page, "/office/");
  const panel = page.locator('[data-role="basis-panel"]');
  await expect(panel).toHaveCount(1);
  await expect(panel).toBeHidden();
  const res = await page.request.get("/api/trades/987654/basis");
  expect(res.status()).toBe(404);
  expect(await res.json()).toEqual({ error: "not_found" });
});
