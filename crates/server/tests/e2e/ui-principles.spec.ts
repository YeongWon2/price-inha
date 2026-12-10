// 화면 모양 원칙(작업 2026-12-10-ui-principles 1-3 · 1-12 · 1-13 · 1-17 · 1-18 · 1-19): 실제 브라우저로 잰다.
// 시연 서버의 모든 화면(홈 · 키 · 사무실 · 폰 · 계좌 · 템플릿 · 규칙 · 기록)을 연다.
import { type Page } from "@playwright/test";
import { SCREENS, ensureTemplate, expect, test } from "./support/fixtures";
import { PHONE } from "./support/phone";

const DESKTOP = { width: 1280, height: 800 };

/** 화면을 열고 불러오는 중 표시가 사라질 때까지 기다린다. */
async function openScreen(page: Page, path: string): Promise<void> {
  await page.goto(path);
  await page.waitForLoadState("load");
  await expect(page.locator('#menu a, #menu [role="link"]').first()).toBeVisible();
  await expect.poll(async () => page.locator('[aria-busy="true"]:visible').count(), { timeout: 10_000 }).toBe(0);
}

test.beforeEach(async ({ page }) => {
  await ensureTemplate(page);
});

// 1-3
test("폰 폭 승인 카드: 거절 · 승인 두 단추의 폭이 같다", async ({ page }) => {
  await page.setViewportSize(PHONE);
  await openScreen(page, "/phone/");
  await page.locator('[data-card="approval"]').evaluate((card) => card.removeAttribute("hidden"));
  const widths = await page
    .locator('[data-card="approval"] .ui-choice button')
    .evaluateAll((buttons) => buttons.map((b) => b.getBoundingClientRect().width));
  expect(widths.length).toBe(2);
  expect(Math.abs(widths[0] - widths[1]), `두 단추 폭 ${widths.join(" · ")}`).toBeLessThanOrEqual(1);
  expect(widths[0], "줄을 나눠 채운다").toBeGreaterThan(PHONE.width * 0.3);
});

// 1-12
test("어느 화면이든 처음 열면 강조색으로 채운 단추가 하나 이하다", async ({ page }) => {
  await page.setViewportSize(DESKTOP);
  for (const path of SCREENS) {
    await openScreen(page, path);
    const filled = await page.evaluate(() => {
      const probe = document.createElement("div");
      probe.style.background = "var(--accent)";
      document.body.append(probe);
      const accent = getComputedStyle(probe).backgroundColor;
      probe.remove();
      return Array.from(document.querySelectorAll<HTMLElement>('button, a, [role="button"], [role="tab"]'))
        .filter((el) => {
          const r = el.getBoundingClientRect();
          return r.width > 0 && r.height > 0 && getComputedStyle(el).visibility !== "hidden";
        })
        .filter((el) => getComputedStyle(el).backgroundColor === accent)
        .map((el) => el.textContent?.trim() ?? "");
    });
    expect(filled.length, `${path}: 강조색 단추 ${JSON.stringify(filled)}`).toBeLessThanOrEqual(1);
  }
});

// 1-13
test("폰 폭(402px)에서 단추 · 탭 · 입력칸 높이가 모두 44px 이상이다", async ({ page }) => {
  await page.setViewportSize(PHONE);
  for (const path of SCREENS) {
    await openScreen(page, path);
    const small = await page.evaluate(() => {
      const textLike = new Set(["", "text", "password", "number", "search", "email", "url", "tel", "date", "time"]);
      return Array.from(
        document.querySelectorAll<HTMLElement>('button, [role="tab"], #menu a, a.ui-button, input, select, textarea'),
      )
        .filter((el) => !(el instanceof HTMLInputElement) || textLike.has(el.getAttribute("type") ?? ""))
        .filter((el) => {
          const r = el.getBoundingClientRect();
          return r.width > 0 && r.height > 0 && getComputedStyle(el).visibility !== "hidden";
        })
        .filter((el) => el.getBoundingClientRect().height < 43.5)
        .map((el) => `${el.tagName.toLowerCase()}${el.id ? `#${el.id}` : ""} "${(el.textContent ?? "").trim().slice(0, 12)}" ${Math.round(el.getBoundingClientRect().height)}px`);
    });
    expect(small, `${path}: 44px보다 낮은 것`).toEqual([]);
  }
});

// 1-17
test("카드 안에 테두리 상자를 또 넣은 곳이 없다", async ({ page }) => {
  await page.setViewportSize(DESKTOP);
  for (const path of SCREENS) {
    await openScreen(page, path);
    const nested = await page.evaluate(() => {
      const isBox = (el: Element): boolean => {
        const s = getComputedStyle(el);
        if (!["block", "grid", "flex", "list-item", "table"].includes(s.display)) return false;
        return (["Top", "Right", "Bottom", "Left"] as const).every((side) => {
          const width = parseFloat(s.getPropertyValue(`border-${side.toLowerCase()}-width`));
          const style = s.getPropertyValue(`border-${side.toLowerCase()}-style`);
          const color = s.getPropertyValue(`border-${side.toLowerCase()}-color`);
          return width >= 1 && style !== "none" && style !== "hidden" && color !== "rgba(0, 0, 0, 0)";
        });
      };
      const skip = "button, input, select, textarea, table, thead, tbody, tr, th, td, img, canvas, svg, #stage, #labels *, dialog, [role=dialog]";
      const out: string[] = [];
      for (const el of Array.from(document.body.querySelectorAll("*"))) {
        if (el.matches(skip) || !isBox(el)) continue;
        const r = el.getBoundingClientRect();
        if (r.width === 0 || r.height === 0) continue;
        let up = el.parentElement;
        while (up && up !== document.body) {
          if (!up.matches(skip) && isBox(up)) {
            out.push(`${up.tagName.toLowerCase()}.${up.className} > ${el.tagName.toLowerCase()}.${el.className}`);
            break;
          }
          up = up.parentElement;
        }
      }
      return out;
    });
    expect(nested, `${path}: 상자 안의 상자`).toEqual([]);
  }
});

// 1-18 · 1-19
test("본문 글은 16px · 정수 px 줄 사이이고 낱말 중간에서 줄이 나뉘지 않는다", async ({ page }) => {
  await page.setViewportSize(DESKTOP);
  for (const path of SCREENS) {
    await openScreen(page, path);
    const report = await page.evaluate(() => {
      const body = getComputedStyle(document.body);
      const bad: string[] = [];
      for (const el of Array.from(document.querySelectorAll<HTMLElement>("body, p, li"))) {
        const r = el.getBoundingClientRect();
        if (el !== document.body && (r.width === 0 || r.height === 0)) continue;
        const s = getComputedStyle(el);
        if (!/^\d+px$/.test(s.lineHeight)) bad.push(`줄 사이 ${el.tagName.toLowerCase()}.${el.className}: ${s.lineHeight}`);
        if (s.wordBreak !== "keep-all") bad.push(`줄 나눔 ${el.tagName.toLowerCase()}.${el.className}: ${s.wordBreak}`);
      }
      return { size: body.fontSize, bad: bad.slice(0, 10) };
    });
    expect(report.size, `${path}: 본문 글자 크기`).toBe("16px");
    expect(report.bad, path).toEqual([]);
  }
});
