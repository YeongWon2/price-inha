// 발표용 시연 시나리오의 공용 도구(결정 45).
// - 시나리오마다 시연 서버(`price-inha demo --no-open`)를 임시 폴더 · 빈 포트로 새로 띄운다. 키 · 바깥 요청 없음.
// - 브라우저는 playwright-core 로 몬다. 저장소에 새 의존성을 넣지 않으려고 화면 패키지(crates/server/web)의
//   node_modules 에 이미 있는 것을 빌려 쓴다(@playwright/test 가 끌고 오는 playwright-core).
// - 화면 아래에 자막 띠를 얹어 발표 때 무엇을 보여 주는지 읽히게 하고, 단계마다 통과 · 막힘을 적는다.
// - 기다리는 구간은 표시해 두었다가, ffmpeg 가 있으면 영상에서 빨리 감는다(없으면 원본 webm 만 남긴다).
import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, openSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

// 기본 시연 날짜. 가짜 시세는 종목 · 날짜로 정해지는데, 이날은 장중에 삼성전자가 손절선에 닿아 팔리고
// 마감 뒤 복기까지 나온다(날에 따라 팀이 사서 들고만 있다가 끝나 복기가 없는 날도 있다).
export const DEMO_DATE = "2026-12-23";
export const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const SECRET_ENV = /(API_KEY|TOKEN|SECRET|PASSWORD|CLIENT_ID)/i;
export const VIEW = { width: 1280, height: 720 };

export function playwright() {
  const require = createRequire(path.join(ROOT, "crates/server/web/package.json"));
  try {
    return require("playwright-core");
  } catch {
    throw new Error("playwright-core 를 찾지 못했어요 — crates/server/web 에서 npm ci 를 먼저 해 주세요");
  }
}

export function binary() {
  if (process.env.PI_DEMO_BIN) return process.env.PI_DEMO_BIN;
  const target = process.env.CARGO_TARGET_DIR ?? path.join(ROOT, "target");
  const name = process.platform === "win32" ? "price-inha.exe" : "price-inha";
  for (const kind of ["release", "debug"]) {
    const file = path.join(target, kind, name);
    if (existsSync(file)) return file;
  }
  throw new Error("price-inha 실행 파일이 없어요 — cargo build --release -p price-inha 를 먼저 해 주세요");
}

async function freePort() {
  for (;;) {
    const port = await new Promise((resolve, reject) => {
      const s = net.createServer();
      s.once("error", reject);
      s.listen(0, "127.0.0.1", () => {
        const p = s.address().port;
        s.close(() => resolve(p));
      });
    });
    if (port !== 7899) return port;
  }
}

/** 시연 서버 하나를 띄운다. 돌려준 `stop()`이 서버를 끄고 임시 폴더를 지운다. */
export async function startDemo({ dayMinutes = 20, date } = {}) {
  const dir = mkdtempSync(path.join(os.tmpdir(), "pi-demo-"));
  const port = await freePort();
  const env = Object.fromEntries(Object.entries(process.env).filter(([k]) => !SECRET_ENV.test(k)));
  env.HOME = dir;
  const logFile = path.join(dir, "server.log");
  const log = openSync(logFile, "w");
  // 시연 날짜를 정하면 그날의 가짜 시세 흐름이 매번 같다(시세는 종목 · 날짜로 정해진다). 서버가 읽는
  // 체험 폴더의 시작점(demo.json)을 미리 써 둔다 — 하루 길이가 같으면 서버는 이 날짜를 그대로 쓴다.
  if (date) {
    mkdirSync(path.join(dir, "home"), { recursive: true });
    writeFileSync(path.join(dir, "home", "demo.json"), JSON.stringify({ date, minutes: dayMinutes, real_ms: Date.now() + 1_000 }));
  }
  const args = ["demo", "--no-open", "--home", path.join(dir, "home"), "--port", String(port), "--demo-day-minutes", String(dayMinutes)];
  const child = spawn(binary(), args, { env, stdio: ["ignore", log, log] });
  const base = `http://127.0.0.1:${port}`;
  const until = Date.now() + 30_000;
  for (;;) {
    if (child.exitCode !== null) throw new Error(`시연 서버가 바로 끝났어요:\n${readFileSync(logFile, "utf8")}`);
    try {
      if ((await fetch(`${base}/`)).ok) break;
    } catch {
      // 아직
    }
    if (Date.now() > until) throw new Error("시연 서버가 30초 안에 뜨지 않았어요");
    await new Promise((r) => setTimeout(r, 200));
  }
  return {
    base,
    stop() {
      child.kill("SIGTERM");
      rmSync(dir, { recursive: true, force: true });
    },
  };
}

// 자막 띠: 글은 이 프로세스가 들고 있다가 새 문서가 뜰 때마다 다시 그린다.
const CAPTION_SCRIPT = () => {
  const draw = (text = window.__piDemoText || "", step = window.__piDemoStep || "") => {
    window.__piDemoText = text;
    window.__piDemoStep = step;
    let box = document.getElementById("pi-demo-caption");
    if (!box) {
      box = document.createElement("div");
      box.id = "pi-demo-caption";
      box.style.cssText =
        "position:fixed;left:0;bottom:0;max-width:880px;border-top-right-radius:10px;z-index:2147483647;pointer-events:none;" +
        "background:rgba(17,24,39,.86);color:#fff;font:600 20px/1.45 sans-serif;padding:12px 22px;" +
        "display:flex;gap:16px;align-items:center";
      document.documentElement.appendChild(box);
    }
    box.innerHTML = "";
    if (step) {
      const tag = document.createElement("span");
      tag.textContent = step;
      tag.style.cssText = "background:#2563eb;border-radius:6px;padding:2px 10px;font-size:16px;white-space:nowrap";
      box.appendChild(tag);
    }
    const line = document.createElement("span");
    line.textContent = text;
    box.appendChild(line);
    box.style.display = text ? "flex" : "none";
  };
  window.__piDemoCaption = draw;
};

/** 시나리오 하나를 돌린다: 서버 · 브라우저 · 녹화 · 단계 기록. */
export async function runScenario(scenario, { outDir, chrome, dayMinutes, date }) {
  const { chromium } = playwright();
  const demo = await startDemo({ dayMinutes: scenario.dayMinutes ?? dayMinutes, date: scenario.date ?? date });
  const videoDir = mkdtempSync(path.join(os.tmpdir(), "pi-demo-video-"));
  try {
    return await record(scenario, { outDir, chrome, chromium, demo, videoDir });
  } finally {
    demo.stop();
    rmSync(videoDir, { recursive: true, force: true });
  }
}

async function record(scenario, { outDir, chrome, chromium, demo, videoDir }) {
  const browser = await chromium.launch({
    executablePath: chrome || undefined,
    args: [
      "--use-gl=swiftshader",
      "--enable-unsafe-swiftshader",
      "--disable-background-networking",
      "--disable-component-update",
      "--no-first-run",
      ...(process.getuid?.() === 0 ? ["--no-sandbox"] : [])],
  });
  try {
    return await play(scenario, { outDir, browser, demo, videoDir });
  } finally {
    await browser.close().catch(() => {});
  }
}

async function play(scenario, { outDir, browser, demo, videoDir }) {
  const context = await browser.newContext({
    viewport: VIEW,
    locale: "ko-KR",
    timezoneId: "Asia/Seoul",
    baseURL: demo.base,
    recordVideo: { dir: videoDir, size: VIEW },
  });
  await context.addInitScript(CAPTION_SCRIPT);
  const page = await context.newPage();
  const t0 = Date.now();
  const steps = [];
  const fast = [];
  const errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  let caption = ["", ""];
  const paint = () => page.evaluate(([t, s]) => window.__piDemoCaption?.(t, s), caption).catch(() => {});
  page.on("domcontentloaded", paint);

  const ctx = {
    page,
    base: demo.base,
    async say(text, step = "") {
      caption = [text, step];
      await paint();
    },
    async go(url) {
      await page.goto(url);
      await page.waitForLoadState("domcontentloaded");
    },
    pause: (ms) => page.waitForTimeout(ms),
    /** 기다리는 구간: 영상에서 빨리 감는다. `until`이 참이 될 때까지(최대 ms). */
    async wait(label, until, ms) {
      const start = (Date.now() - t0) / 1000;
      await ctx.say(`⏩ ${label}`, "기다림");
      const deadline = Date.now() + ms;
      let ok = false;
      while (Date.now() < deadline) {
        try {
          if (await until()) {
            ok = true;
            break;
          }
        } catch {
          // 다시 본다
        }
        await page.waitForTimeout(1_000);
      }
      fast.push([start + 1, (Date.now() - t0) / 1000]);
      return ok;
    },
  };

  let stopped = false;
  for (const [i, s] of scenario.steps.entries()) {
    const label = `${i + 1}/${scenario.steps.length}`;
    const started = Date.now();
    if (stopped) {
      steps.push({ name: s.name, result: "건너뜀", note: "앞 단계가 막혀 건너뜀" });
      continue;
    }
    try {
      await ctx.say(s.caption ?? s.name, label);
      const note = await s.run(ctx);
      steps.push({ name: s.name, result: "통과", note: note || "", seconds: Math.round((Date.now() - started) / 1000) });
    } catch (e) {
      const note = String(e?.message ?? e).split("\n")[0];
      steps.push({ name: s.name, result: "막힘", note, seconds: Math.round((Date.now() - started) / 1000) });
      console.log(`  ✗ ${scenario.id} · ${s.name} — ${note}`);
      await ctx.say(`막힘: ${s.name} — ${note}`, label).catch(() => {});
      await page.waitForTimeout(3_000);
      if (s.required !== false) stopped = true;
    }
  }
  await ctx.say(`끝 — ${scenario.title}`, "끝").catch(() => {});
  await page.waitForTimeout(2_500);
  await context.close();

  const raw = readdirSync(videoDir).find((f) => f.endsWith(".webm"));
  const base = path.join(outDir, scenario.id);
  let video = null;
  if (raw) {
    const webm = `${base}.webm`;
    renameSync(path.join(videoDir, raw), webm);
    video = finishVideo(webm, `${base}.mp4`, fast) ? `${base}.mp4` : webm;
    if (video !== webm) rmSync(webm, { force: true });
  }
  return { id: scenario.id, title: scenario.title, steps, video, pageErrors: errors, seconds: Math.round((Date.now() - t0) / 1000) };
}

/**
 * ffmpeg 가 있으면 기다린 구간을 16배로 빨리 감아 mp4 로 만든다. 없으면 false.
 * 메모리를 적게 쓰도록 구간마다 따로 잘라 인코딩한 뒤 이어 붙인다(한 번에 거르면 영상 전체를 붙잡는다).
 */
function finishVideo(input, output, fast, speed = 16) {
  if (spawnSync("ffmpeg", ["-version"], { stdio: "ignore" }).status !== 0) return false;
  const parts = [];
  let at = 0;
  for (const [a, b] of fast) {
    if (b - a < 3) continue;
    if (a > at) parts.push([at, a, 1]);
    parts.push([a, b, speed]);
    at = b;
  }
  parts.push([at, null, 1]);
  const work = mkdtempSync(path.join(os.tmpdir(), "pi-demo-cut-"));
  try {
    const list = [];
    for (const [i, [a, b, s]] of parts.entries()) {
      const piece = path.join(work, `${String(i).padStart(3, "0")}.mp4`);
      const range = ["-ss", a.toFixed(2), ...(b === null ? [] : ["-to", b.toFixed(2)])];
      const cut = spawnSync(
        "ffmpeg",
        ["-y", "-loglevel", "error", "-threads", "2", ...range, "-i", input, "-an", "-vf", `setpts=PTS/${s},fps=25`, "-c:v", "libx264", "-preset", "veryfast", "-pix_fmt", "yuv420p", "-crf", "23", piece],
        { stdio: "inherit" },
      );
      if (cut.status !== 0) return false;
      if (existsSync(piece)) list.push(`file '${piece}'`);
    }
    const listFile = path.join(work, "list.txt");
    writeFileSync(listFile, list.join("\n"));
    const join = spawnSync("ffmpeg", ["-y", "-loglevel", "error", "-f", "concat", "-safe", "0", "-i", listFile, "-c", "copy", "-movflags", "+faststart", output], { stdio: "inherit" });
    return join.status === 0 && existsSync(output);
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
}
