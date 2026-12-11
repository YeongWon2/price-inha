// \0rolldown/runtime.js
var __defProp = Object.defineProperty;
var __exportAll = (all, flags) => {
	let target = Object.setPrototypeOf({}, null);
	for (var name in all) __defProp(target, name, {
		get: all[name],
		enumerable: true
	});
	if (!(flags & 1)) __defProp(target, Symbol.toStringTag, { value: "Module" });
	return flags & 2 ? target : Object.preventExtensions(target);
};
// src/ui/basis-card.ts
var basis_card_exports = /* @__PURE__ */ __exportAll({
	ABSTAIN: () => ABSTAIN,
	NONE: () => NONE,
	NO_RECORD: () => NO_RECORD,
	readBasisCard: () => readBasisCard
});
/** 옛 매매(칸이 생기기 전)의 글. */
var NO_RECORD = "기록 없음";
/** 빈 칸의 글. */
var NONE = "없음";
/** 기권의 글. */
var ABSTAIN = "기권";
var DIRECTIONS = [
	"bull",
	"bear",
	"neutral"
];
function isObject(value) {
	return typeof value === "object" && value !== null && !Array.isArray(value);
}
/** 서버 글이면 앞뒤 공백을 뗀 것, 비었거나 글이 아니면 `fallback`. */
function text(value, fallback) {
	return typeof value === "string" && value.trim() !== "" ? value.trim() : fallback;
}
/** 글이면 앞뒤 공백을 뗀 것, 비었거나 글이 아니면 "없음". */
function filled(value) {
	return text(value, NONE);
}
function level(value) {
	return typeof value === "number" && Number.isInteger(value) && value >= 0 && value <= 3 ? value : 0;
}
/** 담당 한 줄. `agent`가 글이 아니면 `null`(그 줄만 뺀다). 글은 서버가 보낸 것 그대로다. */
function readRow(value) {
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
		horizon: text(value.horizon_text, `보는 기간 ${NONE}`)
	};
}
function readLeader(value) {
	if (!isObject(value) || typeof value.decision_text !== "string" || value.decision_text === "") return null;
	return {
		decision: value.decision_text,
		summary: filled(value.summary),
		flip: filled(value.flip_condition)
	};
}
/** 서버 몸통(모양이 틀린 칸은 없는 것으로 본다)을 근거 카드 글로 바꾼다. */
function readBasisCard(wire) {
	const body = isObject(wire) ? wire : {};
	const rows = (Array.isArray(body.opinions) ? body.opinions : []).map(readRow).filter((row) => row !== null);
	const leader = readLeader(body.leader);
	return {
		recorded: rows.length > 0 || leader !== null,
		rows,
		votes: filled(body.votes_text),
		leader,
		sources: filled(body.sources_text)
	};
}
export { __exportAll as a, readBasisCard as i, NO_RECORD as n, basis_card_exports as r, NONE as t };
