// 모든 시나리오가 같은 설정 단계로 시작한다(사용자: "설정부터 전부").

/** 겹치는 것 가운데 하나라도 보일 때까지 기다린다(숨은 같은 모양 요소가 앞에 있어도 된다). */
export async function visible(locator, ms = 15_000) {
  const until = Date.now() + ms;
  for (;;) {
    const n = await locator.count();
    for (let i = 0; i < n; i++) if (await locator.nth(i).isVisible()) return locator.nth(i);
    if (Date.now() > until) throw new Error(`${ms / 1000}초 안에 보이지 않음: ${locator}`);
    await new Promise((r) => setTimeout(r, 300));
  }
}

/** 천천히 아래로 내렸다가 위로 올린다(발표 영상에서 화면을 훑어 보이려고). */
export async function glide(page, px = 900, back = true) {
  for (let y = 0; y < px; y += 150) {
    await page.mouse.wheel(0, 150);
    await page.waitForTimeout(350);
  }
  await page.waitForTimeout(800);
  if (back) {
    await page.evaluate(() => window.scrollTo({ top: 0, behavior: "smooth" }));
    await page.waitForTimeout(700);
  }
}

export const setupSteps = [
  {
    name: "설정 화면 열기",
    caption: "설정 화면: 체험판(시연 모드)으로 연결됐고, 시세 세 종목이 들어오고 있어요",
    async run({ page, go, pause }) {
      await go("/");
      await visible(page.getByText("체험판"));
      await visible(page.locator("table tbody tr"));
      await pause(4_500);
    },
  },
  {
    name: "키 화면 둘러보기",
    caption: "키 화면: 실제로는 증권사 · AI 키를 여기에 넣어요. 시연은 키 없이 가짜 시세 · 가짜 AI로 돌아요",
    async run({ page, go, pause }) {
      const open = page.getByRole("button", { name: /설정 열기/ });
      if (await open.count()) {
        await open.first().click();
        await pause(1_500);
      }
      if (!/keys/.test(page.url())) await go("/keys");
      await visible(page.getByText(/키/));
      await pause(1_500);
      await glide(page, 900);
      await pause(1_000);
    },
  },
  {
    name: "템플릿 확인",
    caption: "템플릿: 시연은 스윙(모의중)으로 시작해요. 위험 한도와 운용 방식이 여기 있어요",
    async run({ page, go, pause }) {
      await go("/templates/");
      await visible(page.getByText("지금 쓰는 템플릿"));
      await pause(2_000);
      await glide(page, 600);
      await pause(1_000);
    },
  },
];

/** 사무실을 열고 내 이름표가 설 때까지 기다린다. */
export async function openOffice({ page, go, pause }) {
  await go("/office/");
  await visible(page.locator("#labels .tag.me"), 30_000);
  await pause(2_000);
}

/** 팀 방 채팅에 담당(에이전트) 말이 n개 이상인가. */
export async function agentLines(page) {
  return page.locator("#chat-log .msg.agent").count();
}

/** 계좌 화면 보유 종목이 생겼는가(화면 글로 본다). */
export async function hasHolding(page) {
  const text = await page.locator("body").innerText();
  return !text.includes("보유 종목이 없어요");
}

/** 계좌 화면에서 보유 종목 칸이 자막에 가리지 않게 천천히 내린다. */
export async function showHoldings(page) {
  const head = page.getByText("보유 종목", { exact: true });
  if (await head.count()) {
    await head.first().evaluate((el) => el.scrollIntoView({ behavior: "smooth", block: "start" }));
    await page.waitForTimeout(1_200);
  }
}
