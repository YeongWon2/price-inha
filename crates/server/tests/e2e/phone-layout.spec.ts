// 폰 폭(402px)에서 사무실 · 설정 · 홈이 잘리지 않는다(작업 2026-12-10-mobile-layout).
// 실제 브라우저로 화면 크기를 잰다. 고정 대기 대신 화면이 그려지기를 기다린다.
import { expect, test } from "./support/fixtures";
import { PHONE, heightOf, inViewport, openPhone3d, openPhoneOffice } from "./support/phone";

// 1-2
test("폰 가벼운 화면: 대화가 쌓이는 칸이 화면 높이의 절반 이상이다", async ({ page }) => {
  await openPhoneOffice(page);
  expect(await heightOf(page, "#chat-log")).toBeGreaterThanOrEqual(PHONE.height * 0.5);
});

// 1-3
test("폰 가벼운 화면: 입력칸과 보내기 단추가 화면 안에 보인다", async ({ page }) => {
  await openPhoneOffice(page);
  expect(await inViewport(page, "#chat-form .mention-input"), "입력칸이 화면 밖이다").toBe(true);
  expect(await inViewport(page, "#chat-send"), "보내기 단추가 화면 밖이다").toBe(true);
});

// 1-4
test("폰에서 페이지를 맨 아래까지 내려도 입력칸과 보내기 단추가 화면 안에 보인다", async ({ page }) => {
  await openPhoneOffice(page);
  await page.evaluate(() => window.scrollTo(0, document.documentElement.scrollHeight));
  expect(await inViewport(page, "#chat-form .mention-input"), "입력칸이 화면 밖이다").toBe(true);
  expect(await inViewport(page, "#chat-send"), "보내기 단추가 화면 밖이다").toBe(true);
});

// 1-6
test("폰 3D 화면: 대화가 쌓이는 칸이 화면 높이의 절반 이상이다", async ({ page }) => {
  await openPhone3d(page);
  expect(await heightOf(page, "#chat-log")).toBeGreaterThanOrEqual(PHONE.height * 0.5);
});

// 1-8
test("폰 사무실: 어제 메모는 제목만 보이고 내용은 접혀 있다", async ({ page }) => {
  await openPhoneOffice(page);
  await expect(page.locator("#memos .memo-title")).toBeVisible();
  await expect(page.locator("#memos .memo-body")).toBeHidden();
});

// 1-9
test("폰 사무실: 어제 메모 제목을 누르면 내용이 펼쳐진다", async ({ page }) => {
  await openPhoneOffice(page);
  await expect(page.locator("#memos .memo-body")).toBeHidden();
  await page.locator("#memos .memo-title").click();
  await expect(page.locator("#memos .memo-body")).toBeVisible();
});

// 1-12
test("폰 폭 설정 화면: 입력칸과 등록 단추가 화면 폭 안에 들어간다", async ({ page }) => {
  await page.setViewportSize(PHONE);
  await page.goto("/");
  const open = page.getByRole("button", { name: /설정 열기/ });
  if (await open.isVisible()) await open.click();
  await expect(page.locator("#setup-view")).toBeVisible();
  const outside = await page.locator("#setup-view").evaluate((view) =>
    Array.from(view.querySelectorAll<HTMLElement>("input, button, select, textarea"))
      .filter((el) => {
        const r = el.getBoundingClientRect();
        return r.width > 0 && (r.left < 0 || r.right > window.innerWidth);
      })
      .map((el) => el.id || el.textContent || el.tagName),
  );
  expect(outside, "화면 폭을 넘는 입력칸 · 단추").toEqual([]);
});

// 1-13
test("폰 폭 홈: 시세 표를 옆으로 밀지 않아도 종목 · 현재가 · 거래량이 다 보인다", async ({ page }) => {
  await page.setViewportSize(PHONE);
  await page.goto("/");
  const quotes = page.locator("table", { has: page.locator("thead th", { hasText: "현재가" }) });
  await expect(quotes.locator("tbody tr").first()).toBeVisible();
  const wide = await quotes.evaluate((t) => {
    const wrap = t.parentElement as HTMLElement;
    return wrap.scrollWidth - wrap.clientWidth;
  });
  expect(wide, "시세 표가 옆으로 넘친다").toBeLessThanOrEqual(0);
  for (const name of ["종목", "현재가", "거래량"]) {
    await expect(quotes.locator("thead th", { hasText: name })).toBeVisible();
  }
});
