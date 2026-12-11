// 근거 카드의 순수 모델(server 50차 · additions.md C23 · E53 · R6-4 · R6-5 · V68 · V69, 모양 근거
// docs/domain/origins.md F 1 · 2): 서버가 내려 준 담당별 의견 · 팀장 요약 · 찬반 수 · 자료 이름을
// 화면에 보일 글로 읽는다. 세기 · 정렬과 줄 글(방향 · 확신도 · 보는 기간 · 팀장 결정 · 찬반 수 · 자료)은 서버가
// 정해 보내고(작업 2026-12-11-basis-card-text), 여기서는 받은 차례 그대로 서버 글을 읽기만 한다.
// 히스토리 화면의 매매 하나(`GET /api/trades/{id}`의 `basis`)와 사무실(`GET /api/trades/{id}/basis`)이 같은 것을 쓴다.

import type { Direction } from "../api/types.gen";

export type { Direction };

/** 근거 카드 줄의 색 갈래: 방향 셋과 기권. */
export type Tone = Direction | "abstain";

/** 담당 한 줄(화면 글). */
export interface OpinionRow {
  agent: string;
  /** 담당 이름(서버가 준 것, 없으면 id). */
  name: string;
  abstained: boolean;
  tone: Tone;
  /** "강세" · "약세" · "중립" · "기권". */
  direction: string;
  /** "높음" · "보통" · "낮음", 기권이거나 없으면 "없음". */
  confidence: string;
  /** 확신도 막대 칸 수(0~3). */
  level: number;
  /** 한 줄 이유, 비었으면 "없음". */
  reason: string;
  /** "보는 기간 20거래일", 없으면 "보는 기간 없음". */
  horizon: string;
}

/** 팀장 칸(화면 글). */
export interface LeaderView {
  /** "사기" · "팔기" · "지켜보기". */
  decision: string;
  summary: string;
  flip: string;
}

/** 근거 카드 한 장(화면 글). */
export interface BasisCard {
  /** 의견 · 팀장 요약 기록이 있는가. 없으면 "기록 없음"(칸이 생기기 전 매매). */
  recorded: boolean;
  rows: OpinionRow[];
  /** "강세 n · 약세 n · 중립 n · 기권 n"(서버 글), 없으면 "없음". */
  votes: string;
  /** 팀장 요약 기록이 없으면 `null`. */
  leader: LeaderView | null;
  /** 자료 이름을 " · "로 이은 것, 없으면 "없음". */
  sources: string;
}

/** 옛 매매(칸이 생기기 전)의 글. */
export const NO_RECORD = "기록 없음";
/** 빈 칸의 글. */
export const NONE = "없음";
/** 기권의 글. */
export const ABSTAIN = "기권";

const DIRECTIONS: readonly Direction[] = ["bull", "bear", "neutral"];

type Wire = Record<string, unknown>;

function isObject(value: unknown): value is Wire {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** 서버 글이면 앞뒤 공백을 뗀 것, 비었거나 글이 아니면 `fallback`. */
function text(value: unknown, fallback: string): string {
  return typeof value === "string" && value.trim() !== "" ? value.trim() : fallback;
}

/** 글이면 앞뒤 공백을 뗀 것, 비었거나 글이 아니면 "없음". */
function filled(value: unknown): string {
  return text(value, NONE);
}

function level(value: unknown): number {
  return typeof value === "number" && Number.isInteger(value) && value >= 0 && value <= 3 ? value : 0;
}

/** 담당 한 줄. `agent`가 글이 아니면 `null`(그 줄만 뺀다). 글은 서버가 보낸 것 그대로다. */
function readRow(value: unknown): OpinionRow | null {
  if (!isObject(value) || typeof value.agent !== "string" || value.agent === "") return null;
  const direction = DIRECTIONS.find((d) => d === value.direction) ?? null;
  const abstained = value.abstained === true || direction === null;
  return {
    agent: value.agent,
    name: typeof value.name === "string" && value.name !== "" ? value.name : value.agent,
    abstained,
    tone: abstained || direction === null ? "abstain" : direction,
    direction: text(value.direction_text, ABSTAIN),
    confidence: abstained ? NONE : filled(value.confidence_text),
    level: abstained ? 0 : level(value.confidence_level),
    reason: filled(value.reason_text),
    horizon: text(value.horizon_text, `보는 기간 ${NONE}`),
  };
}

function readLeader(value: unknown): LeaderView | null {
  if (!isObject(value) || typeof value.decision_text !== "string" || value.decision_text === "") return null;
  return { decision: value.decision_text, summary: filled(value.summary), flip: filled(value.flip_condition) };
}

/** 서버 몸통(모양이 틀린 칸은 없는 것으로 본다)을 근거 카드 글로 바꾼다. */
export function readBasisCard(wire: unknown): BasisCard {
  const body = isObject(wire) ? wire : {};
  const list: unknown[] = Array.isArray(body.opinions) ? body.opinions : [];
  const rows = list.map(readRow).filter((row): row is OpinionRow => row !== null);
  const leader = readLeader(body.leader);
  return {
    recorded: rows.length > 0 || leader !== null,
    rows,
    votes: filled(body.votes_text),
    leader,
    sources: filled(body.sources_text),
  };
}
