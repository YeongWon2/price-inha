// 6. 마감 뒤 복기: 시연 하루(20분)를 마감까지 돌려 끝난 매매의 복기 · 결정 메모 · 하루 정리를 본다.
// 복기는 끝난(판) 매매에만 남아서, 매도가 나올 만큼 장중이 긴 기본 하루를 쓴다(16분 반쯤에 복기).
import { openOffice, setupSteps, visible } from "./common.mjs";

export default {
  id: "06-마감-뒤-복기",
  title: "장이 끝나면 복기하고 하루를 정리해요",
  steps: [
    ...setupSteps,
    {
      name: "장 마감까지 사무실 보기",
      caption: "시연 하루는 20분이에요 — 장중 15분 뒤 마감하면 복기 담당이 끝난 매매를 돌아봐요",
      async run(ctx) {
        await openOffice(ctx);
        const { page, wait, say, pause } = ctx;
        const review = page.locator("#chat-log .msg.agent").filter({ has: page.locator(".who strong", { hasText: /^복기$/ }) });
        // 복기가 남았는지는 팀 방의 복기 담당 말이나 하루 정리(GET /api/daily-summary)의 복기 수로 본다.
        const reviews = () =>
          page.evaluate(async () => {
            const r = await fetch("/api/daily-summary", { credentials: "same-origin" });
            return r.ok ? ((await r.json()).reviews ?? 0) : 0;
          });
        const came = await wait("장 마감과 복기를 기다려요 (빨리 감기)", async () => (await review.count()) > 0 || (await reviews()) > 0, 20 * 60_000);
        if (!came) throw new Error("20분 안에 복기가 남지 않았어요");
        await say("복기: 끝난 매매를 돌아보고 다음에 쓸 교훈을 남겨요", "보기");
        const tab = page.locator('#chat-tabs [role="tab"]', { hasText: /^복기/ });
        if (await tab.count()) {
          await tab.first().click();
          await pause(1_000);
        }
        await pause(8_000);
        const line = (await review.count()) ? (await review.last().innerText()).replace(/\s+/g, " ").slice(0, 120) : "";
        return `복기 ${await reviews()}건${line ? ` · ${line}` : ""}`;
      },
    },
    {
      name: "히스토리 · 결정 메모",
      caption: "히스토리: 매매와 결정 메모가 쌓여요 — 5거래일 뒤 수익과 교훈으로 정산돼요",
      async run({ page, go, pause }) {
        await go("/history/");
        await visible(page.locator("main, body"));
        await pause(3_000);
        for (let i = 0; i < 5; i++) {
          await page.mouse.wheel(0, 200);
          await pause(600);
        }
        await pause(2_000);
      },
    },
    {
      name: "폰으로 하루 정리 보기",
      caption: "폰 화면: 한 일 · 손익 · 복기를 하루 정리로 받아요",
      async run({ page, go, pause }) {
        await page.setViewportSize({ width: 420, height: 720 });
        await go("/phone/");
        await visible(page.locator("#daily-summary"));
        await pause(3_000);
        await page.locator("#daily-summary").scrollIntoViewIfNeeded();
        await pause(5_000);
        await page.setViewportSize({ width: 1280, height: 720 });
      },
    },
  ],
};
