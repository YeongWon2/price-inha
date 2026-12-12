// 4. 팀에게 말 걸기: 설정 → 사무실 → @리스크 질문 → 답 → 공지 → 담당 여섯의 확인 → 1:1 부르기.
import { openOffice, setupSteps, visible } from "./common.mjs";

export default {
  id: "04-팀에게-말-걸기",
  title: "사무실에서 팀에게 묻고 공지하기",
  steps: [
    ...setupSteps,
    {
      name: "@리스크에게 묻기",
      caption: "팀 방에서 @로 담당을 불러 물어봐요",
      async run(ctx) {
        await openOffice(ctx);
        const { page, pause } = ctx;
        const replies = page.locator("#chat-log .msg.agent").filter({ has: page.locator(".who strong", { hasText: /^리스크$/ }) });
        const before = await replies.count();
        const input = page.locator(".mention-input");
        await input.click();
        await page.keyboard.type("@", { delay: 150 });
        await visible(page.locator(".mention-option"));
        await pause(1_500);
        await page.locator(".mention-option", { hasText: "@리스크" }).click();
        await page.keyboard.type("오늘 위험 어때?", { delay: 120 });
        await pause(800);
        await page.keyboard.press("Enter");
        await page.waitForFunction(
          ([sel, n]) => document.querySelectorAll(sel).length > n,
          ["#chat-log .msg.agent", 0],
          { timeout: 5_000 },
        ).catch(() => {});
        const until = Date.now() + 40_000;
        while ((await replies.count()) <= before) {
          if (Date.now() > until) throw new Error("40초 안에 리스크가 답하지 않았어요");
          await pause(1_000);
        }
        await pause(6_000);
        return (await replies.last().innerText()).replace(/\s+/g, " ").slice(0, 120);
      },
    },
    {
      name: "공지 보내기",
      caption: "공지: 모두에게 한 번에 알리면 담당 여섯이 하나씩 확인해요",
      async run({ page, pause, wait }) {
        await page.locator(".notice-toggle").click();
        await pause(1_000);
        await page.locator(".mention-input").click();
        await page.keyboard.type("오늘은 신규 매수를 작게 해 주세요", { delay: 100 });
        await page.keyboard.press("Enter");
        const band = page.locator(".notice-band").filter({ hasText: "오늘은 신규 매수를 작게 해 주세요" });
        await visible(band);
        await pause(3_000);
        const done = await wait("담당 여섯의 확인을 기다려요 (빨리 감기)", async () => (await band.locator('.ack[data-state="answered"]').count()) >= 6, 120_000);
        if (!done) throw new Error(`2분 안에 확인이 ${await band.locator('.ack[data-state="answered"]').count()}/6 만 왔어요`);
        await pause(5_000);
      },
    },
    {
      name: "전략 담당 1:1로 부르기",
      caption: "담당을 불러 1:1로 이야기할 수도 있어요 — 캐릭터가 내 자리로 걸어와요",
      required: false,
      async run({ page, pause }) {
        await page.locator('#chat-tabs [role="tab"]', { hasText: /^전략/ }).click();
        await pause(1_000);
        await page.locator("#chat-tabs").getByRole("button", { name: "전략 부르기" }).click();
        await page.locator('#chat-tabs [role="tab"][aria-selected="true"]').filter({ hasText: /^전략/ }).waitFor({ timeout: 40_000 });
        await pause(6_000);
      },
    },
  ],
};
