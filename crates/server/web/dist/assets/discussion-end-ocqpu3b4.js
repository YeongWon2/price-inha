// src/ui/discussion-end.ts
/** 끝난 논의의 앞 글. */
var HEAD = {
	watched: "지켜봄",
	failed: "논의가 끝나지 못함"
};
function isEnd(value) {
	if (typeof value !== "object" || value === null) return false;
	const end = value;
	const text = end.reason_text;
	return typeof end.reason_code === "string" && (text === null || text === void 0 || typeof text === "string") && typeof end.at === "number";
}
/** 끝난 논의의 종류와 그 칸. 칸이 없거나 모양이 틀리면 없음. */
function endOf(fields) {
	if (isEnd(fields.watched)) return ["watched", fields.watched];
	if (isEnd(fields.failed)) return ["failed", fields.failed];
	return null;
}
/** 끝난 논의의 종류. 칸이 없으면 없음. */
function discussionEndKind(fields) {
	return endOf(fields)?.[0] ?? null;
}
/**
* 끝난 논의의 글: `"지켜봄 — <서버 까닭 글>"` · `"논의가 끝나지 못함 — <서버 까닭 글>"`. 서버 까닭 글이 비면 앞 글만.
* 칸이 없으면 없음.
*/
function discussionEndText(fields) {
	const found = endOf(fields);
	if (found === null) return null;
	const [kind, end] = found;
	const reason = end.reason_text;
	return typeof reason === "string" && reason !== "" ? `${HEAD[kind]} — ${reason}` : HEAD[kind];
}
/** 끝난 시각. 칸이 없으면 없음. */
function discussionEndAt(fields) {
	return endOf(fields)?.[1].at ?? null;
}
export { discussionEndKind as n, discussionEndText as r, discussionEndAt as t };
