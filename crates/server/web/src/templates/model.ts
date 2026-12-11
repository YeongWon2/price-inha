// 템플릿 화면의 화면 모델(server 27차 · C28 · F6 · E5 · E28 · E58): 서버 응답을 화면이 그릴 줄로 바꾸는 순수 함수.
// DOM을 만지지 않는다(그리기는 view.ts, 서버 부르기는 screen.ts).

import type {
  CriterionName,
  StyleName,
  TemplateEntry,
  TemplateNeedsApproval,
  TemplateSaved,
  TemplateSaveRefusal,
  TemplateState,
  TemplatesReply,
} from "../api/types.gen";
import { capText, changeRow, fieldLabel, formatValue, isObject, type ChangeRow } from "../ui/fields";

// 칸 이름 · 값 글 · 상한 글 · 바뀐 칸 줄은 규칙 화면과 함께 쓴다(`../ui/fields`).
export { capText, fieldLabel, formatValue, numberLabel, type ChangeRow, type FieldChange } from "../ui/fields";

// 읽기 응답의 형은 서버 구조체에서 ts-rs가 만든 것을 쓴다(결정 42). 옛 이름도 그대로 내보낸다.
export type {
  CriterionName,
  PromotionLine as CriterionView,
  StyleName,
  TemplateEntry,
  TemplateField as FieldView,
  TemplateRevision as RevisionView,
  TemplateNeedsApproval,
  TemplateSaved,
  TemplateSaveRefusal,
  TemplateSaveRefusalCode,
  TemplateState,
  TemplatesReply,
} from "../api/types.gen";

/** 스타일 고르기 단추 차례와 보이는 이름: 단타 · 스윙 · 중장기. */
export const STYLES: ReadonlyArray<readonly [StyleName, string]> = [
  ["day_trade", "단타"],
  ["swing", "스윙"],
  ["long_term", "중장기"],
];

/** 실전 안내(AGENTS 6번 · 결정 17 · E58): "실전 운용 시작" 옆에 늘 보인다. */
export const LIVE_NOTICE = "실전 운용을 시작해도 실제 증권사로 주문은 나가지 않아요. 이 시스템의 주문은 언제나 직접 만든 모의계좌로만 가요.";

/** 화면 칸 표의 줄 하나. */
export interface FieldRow {
  /** 칸 이름(서버 키). */
  key: string;
  /** 보이는 이름(예: `risk_per_trade_pct` → "1회 위험 비율"). 모르는 키는 키 그대로. */
  label: string;
  /** 지금 값 글(퍼센트 칸은 `1%`처럼 `%`를 붙인다). */
  value: string;
  /** 상한 안내 글(예: "상한 2%"). 상한이 없으면 없음. */
  cap: string | null;
  /** 잠겼는가(`editable`의 반대). 잠긴 칸의 입력은 막힌다. */
  locked: boolean;
  /** 값 맞추기로 보낼 수 있는 칸인가(서버 `adjustable`, 위험 칸 일곱). */
  adjustable: boolean;
}

/** 승격 기준 표의 줄 하나. */
export interface PromotionRow {
  criterion: CriterionName;
  /** 보이는 이름(예: "매매 건수"). */
  label: string;
  /** 필요한 값 글. */
  need: string;
  /** 지금 값 글. 아직 없으면 "아직 없음". */
  have: string;
  /** 채웠는가. */
  met: boolean;
  /** 모자란 기준인가(`met`의 반대, F6-5a1). */
  short: boolean;
}

/** 판 이력의 판 하나. */
export interface RevisionRow {
  revision: number;
  at: number;
  changes: ChangeRow[];
  proposal: number | null;
}

/** 값 저장 결과(`POST /api/templates/adjust`의 상태 · 몸통). */
export interface SaveReply {
  status: number;
  body: unknown;
}

/** 상한을 넘은 칸 하나와 그 옆에 보일 상한 안내(예: "상한 2%"). */
export interface CapNote {
  key: string;
  text: string;
}

/**
 * 저장 결과 문구.
 * - `saved`: 저장됨(새 판 번호를 글에 담는다).
 * - `over_cap`: 상한 넘음(E5) — 값은 저장되지 않았고 칸마다 상한 안내(글은 서버 안내).
 * - `needs_approval`: 실전중 위험을 키우는 변경(E28) — "승인 뒤 다음 거래일부터"와 승인 번호.
 * - `locked`: 잠긴 템플릿(409) — 글은 서버 안내.
 * - `failed`: 그 밖의 실패 — 글은 서버 안내(없으면 다시 시도하라는 글).
 */
export type SaveMessage =
  | { kind: "saved"; text: string }
  | { kind: "over_cap"; text: string; fields: CapNote[] }
  | { kind: "needs_approval"; text: string; number: string }
  | { kind: "locked"; text: string }
  | { kind: "failed"; text: string };

/** 상태 배지 글. */
const STATE_LABELS: Readonly<Record<TemplateState, string>> = {
  simulating: "모의중",
  promotion_pending: "승격대기",
  live: "실전중",
  stopped: "멈춤",
};

/** 승격 기준 이름. */
const CRITERION_LABELS: Readonly<Record<CriterionName, string>> = {
  trades: "매매 건수",
  trading_days: "거래일 수",
  net_pnl: "비용 뺀 손익",
  max_drawdown: "최대 낙폭",
  out_of_sample: "표본 밖 성과",
};

/** 응답에서 쓰는 템플릿(`current`의 번호). 없으면 없음. */
export function currentTemplate(reply: TemplatesReply): TemplateEntry | null {
  if (reply.current === null) return null;
  return reply.templates.find((entry) => entry.id === reply.current) ?? null;
}

/** 템플릿 하나 → 칸 표 줄(`fields` 순서 그대로). */
export function fieldRows(entry: TemplateEntry): FieldRow[] {
  return entry.fields.map((field) => ({
    key: field.key,
    label: fieldLabel(field.key),
    value: formatValue(field.key, field.value),
    cap: capText(field.cap),
    locked: !field.editable,
    adjustable: field.adjustable,
  }));
}

/** 템플릿 하나 → 승격 기준 표 줄(`promotion` 순서 그대로). */
export function promotionRows(entry: TemplateEntry): PromotionRow[] {
  return entry.promotion.map((line) => ({
    criterion: line.criterion,
    label: CRITERION_LABELS[line.criterion] ?? line.criterion,
    need: line.need,
    have: line.have ?? "아직 없음",
    met: line.met,
    short: !line.met,
  }));
}

/** 템플릿 하나 → 판 이력 줄(`revisions` 순서 그대로). */
export function revisionRows(entry: TemplateEntry): RevisionRow[] {
  return entry.revisions.map((revision) => ({
    revision: revision.revision,
    at: revision.at,
    proposal: revision.proposal,
    changes: revision.changes.map(changeRow),
  }));
}

/** 상태 글자 → 배지 글(모의중 · 승격대기 · 실전중 · 멈춤). */
export function stateLabel(state: TemplateState): string {
  return STATE_LABELS[state] ?? state;
}

/** 스타일 글자 → 보이는 이름. 서버가 템플릿을 읽지 못해 스타일이 없으면 글자 그대로. */
export function styleLabel(style: StyleName | null): string {
  return STYLES.find(([name]) => name === style)?.[1] ?? String(style);
}

/** 서버 안내 글이 없는 거절(못 보냄 · 서버 오류)의 글. */
const NOT_SAVED = "저장하지 못했어요. 잠시 뒤 다시 시도해 주세요.";

/** 글자 칸 하나(없거나 글자가 아니면 없음). */
function textOf(body: Record<string, unknown>, name: string): string | null {
  const value = body[name];
  return typeof value === "string" ? value : null;
}

/**
 * 값 저장 결과 → 문구. 상한 안내는 `rows`의 상한으로 만든다.
 * - 200 `TemplateNeedsApproval` → 승인 대기(승인 번호를 담은 글).
 * - 200 `TemplateSaved` → 저장됨(새 판 번호를 담은 글).
 * - 그 밖(`TemplateSaveRefusal` · 500 · 못 보냄) → 거절. 글은 서버가 보낸 안내(`message`)를 그대로 쓰고
 *   (작업 2026-12-11-template-save-types), 없으면 [`NOT_SAVED`]. 까닭 글자(`error`)는 결과 줄의 모양(잠김 · 상한
 *   넘음 · 실패)과 상한 넘은 칸에만 쓴다.
 */
export function saveMessage(reply: SaveReply, rows: readonly FieldRow[]): SaveMessage {
  const body = isObject(reply.body) ? reply.body : {};
  if (reply.status === 200 && body.state === ("needs_approval" satisfies TemplateNeedsApproval["state"])) {
    const number = textOf(body, "number" satisfies keyof TemplateNeedsApproval) ?? "";
    return {
      kind: "needs_approval",
      number,
      text: `위험을 키우는 변경이라 승인을 기다려요(승인 번호 ${number}). 승인 뒤 다음 거래일부터 적용돼요.`,
    };
  }
  if (reply.status === 200) {
    const revision = body["revision" satisfies keyof TemplateSaved];
    return { kind: "saved", text: typeof revision === "number" ? `저장했어요 — 판 ${revision}.` : "저장했어요." };
  }
  const text = textOf(body, "message" satisfies keyof TemplateSaveRefusal) ?? NOT_SAVED;
  const error = body["error" satisfies keyof TemplateSaveRefusal];
  if (error === ("over_cap" satisfies TemplateSaveRefusal["error"])) {
    const listed = body["fields" satisfies keyof TemplateSaveRefusal];
    const keys = Array.isArray(listed) ? listed.filter((key): key is string => typeof key === "string") : [];
    const fields: CapNote[] = keys.map((key) => {
      const cap = rows.find((row) => row.key === key)?.cap;
      return { key, text: cap ?? "허용 범위를 벗어났어요" };
    });
    return { kind: "over_cap", fields, text };
  }
  if (error === ("locked" satisfies TemplateSaveRefusal["error"])) return { kind: "locked", text };
  return { kind: "failed", text };
}
