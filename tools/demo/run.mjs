#!/usr/bin/env node
// 발표용 시연 시나리오를 돌리고 영상으로 남긴다(결정 45).
//   node tools/demo/run.mjs [--only 02,05] [--out <폴더>] [--chrome <실행 파일>] [--day-minutes 20] [--date YYYY-MM-DD] [--jobs 3]
// - 결과: <폴더>/<시나리오>.mp4(ffmpeg 가 없으면 .webm) · <폴더>/결과.md · <폴더>/결과.json
// - 시나리오마다 시연 서버를 새로 띄운다(가짜 시세 · 가짜 AI · 모의계좌, 키 없음, 바깥 요청 없음).
import { mkdirSync, readdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { DEMO_DATE, ROOT, runScenario } from "./lib.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const opt = (name, fallback) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : fallback;
};
const only = opt("--only", "").split(",").filter(Boolean);
const outDir = path.resolve(opt("--out", path.join(ROOT, "target", "demo-videos")));
const chrome = opt("--chrome", process.env.PI_DEMO_CHROME);
const dayMinutes = Number(opt("--day-minutes", "20"));
const jobs = Math.max(1, Number(opt("--jobs", "3")));
// 시연 날짜: 가짜 시세는 종목 · 날짜로 정해져서, 날짜를 고정하면 매번 같은 흐름이 나온다. "today"면 오늘.
const dateOpt = opt("--date", DEMO_DATE);
const date = dateOpt === "today" ? undefined : dateOpt;
mkdirSync(outDir, { recursive: true });

const files = readdirSync(path.join(here, "scenarios"))
  .filter((f) => /^\d\d-.*\.mjs$/.test(f))
  .filter((f) => only.length === 0 || only.some((o) => f.startsWith(o)))
  .sort();
const scenarios = [];
for (const f of files) scenarios.push((await import(pathToFileURL(path.join(here, "scenarios", f)))).default);

// 한 시나리오의 놓친 오류가 나머지 녹화를 끊지 않게 적고 넘어간다.
process.on("unhandledRejection", (e) => console.error(`놓친 오류: ${e?.message ?? e}`));

const results = new Array(scenarios.length);
let next = 0;
async function worker() {
  while (next < scenarios.length) {
    const i = next++;
    const s = scenarios[i];
    console.log(`▶ ${s.id} 시작`);
    try {
      results[i] = await runScenario(s, { outDir, chrome, dayMinutes, date });
    } catch (e) {
      results[i] = { id: s.id, title: s.title, steps: [], video: null, error: String(e?.message ?? e) };
    }
    const r = results[i];
    const bad = r.steps.filter((x) => x.result !== "통과").length;
    console.log(`■ ${s.id} 끝 — 단계 ${r.steps.length - bad}/${r.steps.length} 통과${r.error ? ` · 실패: ${r.error}` : ""}`);
  }
}
await Promise.all(Array.from({ length: Math.min(jobs, scenarios.length) }, worker));

const lines = ["# 시연 시나리오 결과", ""];
for (const r of results) {
  lines.push(`## ${r.id} — ${r.title}`, "");
  if (r.error) lines.push(`- 시나리오를 돌리지 못함: ${r.error}`);
  if (r.video) lines.push(`- 영상: ${path.basename(r.video)}${r.seconds ? ` (실제 ${Math.round(r.seconds / 60)}분 남짓)` : ""}`);
  for (const s of r.steps) lines.push(`- ${s.result} · ${s.name}${s.note ? ` — ${s.note}` : ""}`);
  if (r.pageErrors?.length) lines.push(`- 화면 오류 ${r.pageErrors.length}건: ${r.pageErrors.slice(0, 3).join(" / ")}`);
  lines.push("");
}
writeFileSync(path.join(outDir, "결과.md"), lines.join("\n"));
writeFileSync(path.join(outDir, "결과.json"), JSON.stringify(results, null, 2));
console.log(lines.join("\n"));
const failed = results.some((r) => r.error || r.steps.some((s) => s.result !== "통과"));
process.exit(failed ? 1 : 0);
