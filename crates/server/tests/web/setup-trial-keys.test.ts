// (작업 2026-12-09-demo-fixed-keys 1-9) 체험판의 설정 화면: 가짜 키가 이미 등록돼 있어 키마다 "체험판 가짜 키로 등록됨"이
// 보이고, 키를 넣는 칸과 등록 버튼이 없다. 종목 칸은 그대로다. 실제판(trial 없음)은 아무것도 바꾸지 않는다.
// @vitest-environment jsdom
import { afterEach, describe, expect, it } from "vitest";
import { TRIAL_KEY_BADGE, fixTrialKeys } from "../../web/src/setup/trial";

/** 설정 화면의 키 자리들(index.html · 공급자 칸과 같은 모양)을 만든다. */
function page(): HTMLElement {
  const root = document.createElement("div");
  root.innerHTML = `
    <div class="item" id="box-broker">
      <h3>증권사 키 (필수) <span id="reg-broker" class="badge"></span></h3>
      <input id="f-client-id" type="password"><input id="f-client-secret" type="password">
      <button id="b-broker" type="button">증권사 키 등록</button>
    </div>
    <div class="item" id="box-ai">
      <h3>AI 연결 <span id="reg-ai" class="badge"></span></h3>
      <label class="pick"><input id="ai-pick-api" type="radio" name="ai-method" value="api_key"> API 키</label>
      <label class="pick"><input id="ai-pick-cli" type="radio" name="ai-method" value="cli"> CLI</label>
      <div id="ai-api-box"><input id="f-api-key" type="password"><button id="b-ai-key" type="button">API 키 등록</button></div>
      <div id="ai-cli-box"><input id="f-cli-command" type="text"><button id="b-ai-cli" type="button">확인</button></div>
    </div>
    <div class="item" id="box-symbols">
      <h3>지켜볼 종목 <span id="reg-symbols" class="badge"></span></h3>
      <input id="f-symbols" type="text"><button id="b-symbols" type="button">종목 등록</button>
    </div>
    <div class="slot" id="box-dart">
      <h4>DART 키 <span id="reg-slot-dart" class="badge"></span></h4>
      <input id="f-slot-dart" type="password"><button id="b-slot-dart" type="button">등록</button>
    </div>
    <div class="slot" id="provider-naver_news">
      <h4>네이버 뉴스 <span id="reg-provider-naver_news" class="badge"></span></h4>
      <input id="f-provider-naver_news-client_id" type="password"><button id="b-provider-naver_news" type="button">등록</button>
    </div>`;
  document.body.append(root);
  return root;
}

const KEY_BOXES = ["box-broker", "box-ai", "box-dart", "provider-naver_news"];
const KEY_BADGES = ["reg-broker", "reg-ai", "reg-slot-dart", "reg-provider-naver_news"];

function controls(id: string): number {
  return document.getElementById(id)?.querySelectorAll("input, button").length ?? -1;
}

afterEach(() => {
  document.body.replaceChildren();
});

describe("설정 화면 · 체험판 가짜 키 고정", () => {
  it("체험판이면 키마다 '체험판 가짜 키로 등록됨'이 보이고 키 칸과 등록 버튼이 없다", () => {
    // 검증: V54 E56
    page();
    fixTrialKeys(document, { trial: true, demo: true });
    expect(TRIAL_KEY_BADGE).toBe("체험판 가짜 키로 등록됨");
    for (const id of KEY_BADGES) {
      expect(document.getElementById(id)?.textContent).toBe(TRIAL_KEY_BADGE);
    }
    for (const id of KEY_BOXES) {
      expect(controls(id)).toBe(0);
    }
    // 종목은 키가 아니라 그대로 바꿀 수 있다.
    expect(controls("box-symbols")).toBe(2);
  });

  it("다시 불러도 그대로다", () => {
    // 검증: V54
    page();
    fixTrialKeys(document, { trial: true });
    fixTrialKeys(document, { trial: true });
    for (const id of KEY_BADGES) {
      expect(document.getElementById(id)?.textContent).toBe(TRIAL_KEY_BADGE);
    }
  });

  it("실제판(trial 없음)은 아무것도 바꾸지 않는다", () => {
    // 검증: V54
    page();
    fixTrialKeys(document, { demo: true });
    fixTrialKeys(document, {});
    expect(controls("box-broker")).toBe(3);
    expect(controls("box-dart")).toBe(2);
    expect(document.getElementById("reg-broker")?.textContent).toBe("");
  });
});
