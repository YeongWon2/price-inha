// 69차: 끝난 논의의 글(M2 상태표는 그대로 — 표시만). 서버가 논의중 매매에 붙이는 칸
// `watched: {"reason_code", "reason_text", "at"}`(지켜보기로 끝남) · `failed: {...}`(오류로 끝남)을 그릴 글로 바꾼다.
// 히스토리 화면(매매 줄 · 상태 흐름)과 사무실 근거 패널이 같은 글을 쓴다. DOM을 만지지 않는다.
// (작업 2026-12-11-history-list-types) 까닭 글은 서버가 정한 `reason_text`를 그대로 쓴다. 화면은 앞 글만 정한다.

import type { DiscussionEnd } from "../api/types.gen";

/** 끝난 논의 하나: 까닭 코드 · 서버 까닭 글 · 끝난 시각(유닉스 밀리초). 서버 구조체에서 만든 형(결정 42). */
export type { DiscussionEnd } from "../api/types.gen";

/** 끝난 논의 칸을 가질 수 있는 것(매매 목록의 줄 · 매매 하나 · 근거). */
export interface EndFields {
  watched?: DiscussionEnd;
  failed?: DiscussionEnd;
}

/** 끝난 논의의 종류. */
export type EndKind = "watched" | "failed";

/** 끝난 논의의 앞 글. */
const HEAD: Readonly<Record<EndKind, string>> = { watched: "지켜봄", failed: "논의가 끝나지 못함" };

function isEnd(value: unknown): value is DiscussionEnd {
  if (typeof value !== "object" || value === null) return false;
  const end = value as { reason_code?: unknown; reason_text?: unknown; at?: unknown };
  const text = end.reason_text;
  return (
    typeof end.reason_code === "string" &&
    (text === null || text === undefined || typeof text === "string") &&
    typeof end.at === "number"
  );
}

/** 끝난 논의의 종류와 그 칸. 칸이 없거나 모양이 틀리면 없음. */
function endOf(fields: EndFields): [EndKind, DiscussionEnd] | null {
  if (isEnd(fields.watched)) return ["watched", fields.watched];
  if (isEnd(fields.failed)) return ["failed", fields.failed];
  return null;
}

/** 끝난 논의의 종류. 칸이 없으면 없음. */
export function discussionEndKind(fields: EndFields): EndKind | null {
  return endOf(fields)?.[0] ?? null;
}

/**
 * 끝난 논의의 글: `"지켜봄 — <서버 까닭 글>"` · `"논의가 끝나지 못함 — <서버 까닭 글>"`. 서버 까닭 글이 비면 앞 글만.
 * 칸이 없으면 없음.
 */
export function discussionEndText(fields: EndFields): string | null {
  const found = endOf(fields);
  if (found === null) return null;
  const [kind, end] = found;
  const reason = end.reason_text;
  return typeof reason === "string" && reason !== "" ? `${HEAD[kind]} — ${reason}` : HEAD[kind];
}

/** 끝난 시각. 칸이 없으면 없음. */
export function discussionEndAt(fields: EndFields): number | null {
  return endOf(fields)?.[1].at ?? null;
}
