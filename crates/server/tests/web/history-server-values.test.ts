// 88차(작업 2026-12-11-history-list-types, 1-6 · 1-7): 끝난 논의의 까닭 글은 서버가 보낸 `reason_text`를 그대로
// 쓴다. 화면은 앞 글("지켜봄" · "논의가 끝나지 못함")만 정하고, 까닭 코드를 쉬운 말로 바꾸는 표를 따로 두지 않는다.
import { describe, expect, it } from "vitest";
import { discussionEndText } from "../../web/src/ui/discussion-end";

const AT = Date.UTC(2026, 11, 11, 1, 30);

describe("끝난 논의의 서버 까닭 글", () => {
  it("서버 까닭 글이 있으면 앞 글 뒤에 그 글을 그대로 붙인다", () => {
    // 검증: 1-6
    expect(
      discussionEndText({ watched: { reason_code: "brand_new_reason", reason_text: "서버가 정한 글", at: AT } }),
    ).toBe("지켜봄 — 서버가 정한 글");
    expect(
      discussionEndText({ failed: { reason_code: "discussion_error", reason_text: "서버 오류 글", at: AT } }),
    ).toBe("논의가 끝나지 못함 — 서버 오류 글");
  });

  it("서버 까닭 글이 비면 아는 까닭 코드라도 앞 글만 쓴다", () => {
    // 검증: 1-7
    expect(discussionEndText({ watched: { reason_code: "missing_data", reason_text: null, at: AT } })).toBe("지켜봄");
    expect(discussionEndText({ failed: { reason_code: "discussion_error", reason_text: null, at: AT } })).toBe(
      "논의가 끝나지 못함",
    );
  });
});
