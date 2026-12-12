// 5. 안전 장치: 설정 → 계좌 → 전체 정지 → 확인 창 → 정지 상태 → 사람이 다시 시작.
import { setupSteps, visible } from "./common.mjs";

export default {
  id: "05-전체-정지",
  title: "버튼 하나로 팀 전체를 멈춰요",
  steps: [
    ...setupSteps,
    {
      name: "계좌와 팀 상태 보기",
      caption: "계좌: 팀 상태 · 모의계좌 잔고 · 낙폭 한도를 한눈에 봐요",
      async run({ page, go, pause }) {
        await go("/account/");
        await visible(page.locator('[data-role="team"]'));
        await pause(4_000);
      },
    },
    {
      name: "전체 정지",
      caption: "전체 정지를 누르면 확인 창이 뜨고, 확인하면 새 주문이 모두 막혀요",
      async run({ page, pause }) {
        await page.locator('[data-role="team"] button[data-action="stop"]').click();
        const dialog = page.locator('[role="dialog"][data-role="confirm"]');
        await visible(dialog);
        await pause(3_000);
        await dialog.locator('button[data-answer="confirm"]').click();
        await page.locator('[data-role="team-state"]').filter({ hasText: "전체 정지" }).waitFor({ timeout: 10_000 });
        await pause(4_000);
        return (await page.locator('[data-role="team-state"]').innerText()).trim();
      },
    },
    {
      name: "사무실에서도 멈춘 것 보기",
      caption: "사무실에서도 팀이 멈춘 상태로 보여요",
      required: false,
      async run({ page, go, pause }) {
        await go("/office/");
        await visible(page.locator("#labels .tag.me"), 30_000);
        await pause(5_000);
      },
    },
    {
      name: "다시 시작",
      caption: "멈춘 팀은 사람이 다시 시작을 눌러야 돌아와요",
      async run({ page, go, pause }) {
        await go("/account/");
        const restart = page.locator('button[data-action="restart"]');
        await visible(restart);
        await restart.click();
        const dialog = page.locator('[role="dialog"][data-role="confirm"]');
        if (await dialog.count()) {
          await pause(1_500);
          await dialog.locator('button[data-answer="confirm"]').click().catch(() => {});
        }
        const said = await visible(page.locator('[data-role="restart-result"]').filter({ hasText: "다시 시작" }), 10_000);
        await pause(5_000);
        return (await said.innerText()).trim();
      },
    },
  ],
};
