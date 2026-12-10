// 폰 폭에서 지금도 지켜지는 모양 · 넓은 화면 배치를 지킨다(동작 잠금, 작업 2026-12-10-mobile-layout).
import { ensureTemplate, expect, test } from "./support/fixtures";
import { PHONE, heightOf, openPhone3d, openPhoneOffice, overflowX } from "./support/phone";

// 1-1
test("폰 가벼운 화면: 담당 여섯 칸이 목록 안에서 따로 내리지 않아도 모두 보인다", async ({ page }) => {
  await openPhoneOffice(page);
  const hidden = await page.locator("#light").evaluate((el) => el.scrollHeight - el.clientHeight);
  expect(hidden, "담당 목록 안에 가려져 내려야 보이는 칸이 있다").toBeLessThanOrEqual(1);
});

// 1-5
test("폰 3D 화면: 3D 그림이 화면 높이의 40% 이상이다", async ({ page }) => {
  await openPhone3d(page);
  expect(await heightOf(page, "#stage")).toBeGreaterThanOrEqual(PHONE.height * 0.4);
});

// 1-7
test("폰 3D 화면: 페이지가 가로로 넘치지 않는다", async ({ page }) => {
  await openPhone3d(page);
  expect(await overflowX(page)).toBeLessThanOrEqual(0);
});

// 1-10
test("넓은 화면(1280px) 사무실: 대화 칸이 담당 자리의 오른쪽 옆에 있다", async ({ page }) => {
  await ensureTemplate(page);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto("/office/");
  await expect(page.locator("#labels .tag.me")).toBeVisible();
  const place = await page.locator("#stage").boundingBox();
  const chat = await page.locator("#chat").boundingBox();
  expect(place && chat, "사무실 자리와 대화 칸이 그려지지 않았다").toBeTruthy();
  if (!place || !chat) return;
  expect(chat.x, "대화 칸이 사무실 자리의 오른쪽에 있지 않다").toBeGreaterThanOrEqual(place.x + place.width - 1);
  expect(Math.abs(chat.y - place.y), "대화 칸이 사무실 자리 옆(같은 높이)에 있지 않다").toBeLessThanOrEqual(1);
});

// 1-11
test("폰 폭에서 설정 · 사무실 · 계좌 · 템플릿 · 규칙 · 히스토리 화면이 가로로 넘치지 않는다", async ({ page }) => {
  await ensureTemplate(page);
  await page.setViewportSize(PHONE);
  for (const path of ["/", "/office/", "/account/", "/templates/", "/rules/", "/history/"]) {
    await page.goto(path);
    await expect(page.getByRole("navigation", { name: "주 메뉴" })).toBeVisible();
    await page.waitForLoadState("networkidle");
    expect(await overflowX(page), `${path} 가 가로로 넘친다`).toBeLessThanOrEqual(0);
  }
});

