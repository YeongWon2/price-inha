// 1. 처음 켜서 둘러보기: 설정 → 키 → 템플릿 → 사무실 → 첫 팀 논의 → 규칙.
import { agentLines, openOffice, setupSteps, visible } from "./common.mjs";

export default {
  id: "01-처음-켜서-둘러보기",
  title: "처음 켜서 둘러보기",
  steps: [
    ...setupSteps,
    {
      name: "사무실 들어가기",
      caption: "사무실: AI 담당 여섯(뉴스 공시 시세 · 전략 · 리스크 · 복기 · 매매 · 팀장)이 한 방에서 일해요",
      async run(ctx) {
        await openOffice(ctx);
        const { page, pause } = ctx;
        for (const name of ["입체", "위에서", "전체 보기"]) {
          const button = page.getByRole("button", { name, exact: true });
          if (await button.count()) {
            await button.first().click();
            await pause(2_200);
          }
        }
        const legend = page.locator("[data-legend-toggle]");
        if (await legend.count()) {
          await legend.click();
          await pause(2_500);
          await legend.click();
        }
      },
    },
    {
      name: "첫 공시와 팀 논의 보기",
      caption: "장이 열리면 공시가 들어오고, 담당들이 팀 방에서 의견을 나눠요",
      async run(ctx) {
        const { page, wait, say, pause } = ctx;
        const seen = await wait("장이 열리고 첫 공시가 올 때까지 (영상에서는 빨리 감아요)", async () => (await agentLines(page)) >= 3, 6 * 60_000);
        if (!seen) throw new Error("6분 안에 팀 논의가 보이지 않았어요");
        await say("공시 하나에 전략 · 리스크가 의견을 내고, 팀장이 판단해요", "보기");
        await pause(8_000);
        return `담당 말 ${await agentLines(page)}개`;
      },
    },
    {
      name: "규칙 화면",
      caption: "규칙: 팀이 지키는 규칙과 지침을 여기서 봐요",
      async run({ page, go, pause }) {
        await go("/rules/");
        await visible(page.locator("main, body"));
        await pause(3_000);
        for (let i = 0; i < 4; i++) {
          await page.mouse.wheel(0, 200);
          await pause(500);
        }
        await pause(1_500);
      },
    },
  ],
};
