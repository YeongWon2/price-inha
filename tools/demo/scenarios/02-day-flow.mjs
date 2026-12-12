// 2. 공시에서 체결까지 하루 흐름: 설정 → 사무실 논의 → 모의 주문 체결 → 계좌 → 히스토리.
import { agentLines, hasHolding, openOffice, setupSteps, showHoldings, visible } from "./common.mjs";

export default {
  id: "02-공시에서-체결까지",
  title: "공시에서 모의 체결까지 하루 흐름",
  steps: [
    ...setupSteps,
    {
      name: "사무실에서 팀 논의 보기",
      caption: "사무실: 공시가 오면 담당들이 논의하고 팀장이 살지 말지 정해요",
      async run(ctx) {
        await openOffice(ctx);
        const { page, wait, say, pause } = ctx;
        const seen = await wait("첫 공시와 팀 논의를 기다려요 (빨리 감기)", async () => (await agentLines(page)) >= 3, 6 * 60_000);
        if (!seen) throw new Error("6분 안에 팀 논의가 보이지 않았어요");
        await say("전략은 비중을 작게 시작하자고, 리스크는 손절가를 제안해요", "보기");
        await pause(8_000);
      },
    },
    {
      name: "모의 주문 체결 확인",
      caption: "계좌: 팀이 정한 주문이 모의계좌에서 체결되면 보유 종목에 나타나요",
      async run(ctx) {
        const { page, go, wait, say, pause } = ctx;
        await go("/account/");
        await visible(page.getByText("모의계좌"));
        await pause(2_500);
        const filled = await wait(
          "첫 체결을 기다려요 (빨리 감기)",
          async () => {
            await page.reload();
            await page.waitForTimeout(1_500);
            return hasHolding(page);
          },
          8 * 60_000,
        );
        if (!filled) throw new Error("8분 안에 보유 종목이 생기지 않았어요");
        await say("체결됐어요 — 보유 종목 · 평가액 · 오늘 손익이 바로 바뀌어요 (실제 주문은 나가지 않아요)", "보기");
        await pause(4_000);
        await showHoldings(page);
        await pause(5_000);
      },
    },
    {
      name: "히스토리에서 매매 근거 보기",
      caption: "히스토리: 왜 샀는지 근거와 누가 무슨 말을 했는지 매매마다 남아요",
      async run({ page, go, pause }) {
        await go("/history/");
        await visible(page.locator("main, body"));
        await pause(3_000);
        const first = page.locator("[data-trade], [data-role='trade'], li, tr").filter({ hasText: /005930|000660|035420|삼성|하이닉스|NAVER/ });
        if (await first.count()) {
          await first.first().click().catch(() => {});
          await pause(4_000);
        }
        for (let i = 0; i < 4; i++) {
          await page.mouse.wheel(0, 200);
          await pause(600);
        }
        await pause(2_000);
      },
    },
  ],
};
