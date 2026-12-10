// 폰 폭 화면 시험의 도우미(작업 2026-12-10-mobile-layout).
import { type Page } from "@playwright/test";
import { ensureTemplate, expect } from "./fixtures";

export const PHONE = { width: 402, height: 700 };

/** 폰 크기로 사무실을 열고 가벼운 화면의 담당 여섯 칸이 그려지기를 기다린다. */
export async function openPhoneOffice(page: Page): Promise<void> {
  await ensureTemplate(page);
  await page.setViewportSize(PHONE);
  await page.goto("/office/");
  await expect(page.locator("#light-list > li")).toHaveCount(6);
}

/** 폰 사무실에서 3D 화면으로 바꾸고 내 이름표가 서기를 기다린다. */
export async function openPhone3d(page: Page): Promise<void> {
  await openPhoneOffice(page);
  await page.locator("#view-toggle").click();
  await expect(page.locator("#stage")).toBeVisible();
  await expect(page.locator("#labels .tag.me")).toBeVisible();
}

/** 요소의 높이(px). */
export async function heightOf(page: Page, selector: string): Promise<number> {
  const box = await page.locator(selector).boundingBox();
  expect(box, `${selector} 가 그려지지 않았다`).not.toBeNull();
  return box?.height ?? 0;
}

/** 요소가 지금 보이는 화면(뷰포트) 안에 온전히 있는가. */
export async function inViewport(page: Page, selector: string): Promise<boolean> {
  return page.locator(selector).evaluate((el) => {
    const r = el.getBoundingClientRect();
    return r.height > 0 && r.top >= 0 && r.bottom <= window.innerHeight && r.left >= 0 && r.right <= window.innerWidth;
  });
}

/** 페이지가 가로로 넘친 폭(px, 0 이하면 넘치지 않음). */
export async function overflowX(page: Page): Promise<number> {
  return page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
}
