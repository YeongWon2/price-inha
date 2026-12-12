// 3. 승인 요청: 설정 → 템플릿에서 자동 주문 금액 한도를 낮춤 → 큰 주문이 승인 요청으로 옴 → 사무실에서 승인.
import { glide, hasHolding, openOffice, setupSteps, showHoldings, visible } from "./common.mjs";

export default {
  id: "03-승인-요청",
  title: "한도를 넘는 주문은 사람에게 승인을 받아요",
  steps: [
    ...setupSteps,
    {
      name: "자동 주문 금액 한도 낮추기",
      caption: "템플릿: '자동 주문 금액 한도'를 15%에서 1%로 낮춰요 — 이보다 큰 주문은 사람 승인을 받아요",
      async run({ page, go, pause }) {
        await go("/templates/");
        await visible(page.getByText("지금 쓰는 템플릿"));
        const row = page.locator("tr").filter({ hasText: "자동 주문 금액 한도" }).first();
        await row.scrollIntoViewIfNeeded();
        await pause(1_500);
        const input = row.locator("input");
        await input.click();
        await page.keyboard.type("1", { delay: 200 });
        await pause(1_000);
        await page.getByRole("button", { name: "저장", exact: true }).click();
        await pause(2_500);
        await page.reload();
        const now = page.locator("tr").filter({ hasText: "자동 주문 금액 한도" }).first();
        await now.scrollIntoViewIfNeeded();
        const text = await now.innerText();
        if (!/\b1%/.test(text)) throw new Error(`저장 뒤 값이 1%로 보이지 않아요: ${text.replace(/\s+/g, " ")}`);
        await pause(2_500);
        await glide(page, 0);
        return text.replace(/\s+/g, " ");
      },
    },
    {
      name: "승인 요청 받고 승인하기",
      caption: "사무실: 팀이 사려는 금액이 한도를 넘으면 승인 카드가 떠요",
      async run(ctx) {
        await openOffice(ctx);
        const { page, wait, say, pause } = ctx;
        const tried = [];
        // 주문 전 점검(값이 움직임 등)으로 승인 뒤에도 거절될 수 있다. 그러면 다음 승인 카드를 한 번 더 기다린다.
        for (let attempt = 1; attempt <= 3; attempt++) {
          const card = page.locator("[data-approval]:not([data-demo-seen])");
          const came = await wait("승인 요청을 기다려요 (빨리 감기)", async () => (await card.count()) > 0 && (await card.first().isVisible()), 8 * 60_000);
          if (!came) throw new Error(`승인 카드가 오지 않았어요${tried.length ? ` (앞서: ${tried.join(" / ")})` : ""}`);
          const number = await card.first().getAttribute("data-approval");
          // 표시를 단 뒤에는 `card`가 이 카드를 더는 가리키지 않으니 번호로 다시 잡는다.
          const first = page.locator(`[data-approval="${number}"]`);
          await first.evaluate((el) => el.setAttribute("data-demo-seen", "1"));
          await say("승인 카드: 무엇을 얼마나 사려는지, 한도가 어떻게 바뀌는지 보여 줘요", "보기");
          await pause(6_000);
          await say("승인을 누르면 그때 모의 주문이 나가요 (폰 화면에서도 같은 카드로 승인할 수 있어요)", "보기");
          await pause(1_500);
          const answers = [];
          const listen = (r) => {
            if (r.url().includes(`/api/approvals/${number}/approve`)) answers.push(r);
          };
          page.on("response", listen);
          await first.locator('button[data-verb="approve"]').click();
          const until = Date.now() + 20_000;
          while (answers.length === 0 && Date.now() < until) {
            const note = await page.locator(`[data-approval="${number}"] [data-part="result"]`).innerText().catch(() => "");
            if (note.includes("지문")) break; // 카드와 지문이 달라 보내지 않음
            await pause(300);
          }
          page.off("response", listen);
          const res = answers[0];
          if (!res) {
            tried.push(`${number}: 보내지 못함`);
            continue;
          }
          const body = await res.json().catch(() => ({}));
          if (res.ok()) {
            await pause(4_000);
            return `승인 ${number} → ${body.result ?? res.status()}${tried.length ? ` (앞선 시도: ${tried.join(" / ")})` : ""}`;
          }
          tried.push(`${number}: ${res.status()} ${body.result ?? ""} ${body.reason ?? ""}`.trim());
          await say(`승인했지만 주문 전 점검에서 거절됐어요 — ${body.reason ?? res.status()}. 다음 요청을 기다려요`, "보기");
          await pause(4_000);
        }
        throw new Error(`승인이 세 번 모두 거절됐어요: ${tried.join(" / ")}`);
      },
    },
    {
      name: "승인한 주문 체결 보기",
      caption: "계좌: 승인한 모의 주문이 체결돼 보유 종목에 들어왔어요",
      async run({ page, go, wait, pause }) {
        await go("/account/");
        await visible(page.getByText("모의계좌"));
        const filled = await wait(
          "체결을 기다려요 (빨리 감기)",
          async () => {
            await page.reload();
            await page.waitForTimeout(1_500);
            return hasHolding(page);
          },
          3 * 60_000,
        );
        if (!filled) throw new Error("3분 안에 보유 종목이 생기지 않았어요");
        await showHoldings(page);
        await pause(6_000);
      },
    },
    {
      name: "폰 화면 보기",
      caption: "폰 화면: 밖에서도 알림 · 승인 카드 · 하루 정리를 봐요",
      required: false,
      async run({ page, go, pause }) {
        await page.setViewportSize({ width: 420, height: 720 });
        await go("/phone/");
        await pause(5_000);
        await page.setViewportSize({ width: 1280, height: 720 });
      },
    },
  ],
};
