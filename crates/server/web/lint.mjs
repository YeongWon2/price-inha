// 화면 린트(결정 23 · 41): Oxlint(형 정보는 oxlint-tsgolint)를 crates/server 에서 web/.oxlintrc.json 으로 돌린다 —
// `npm run lint [-- 파일…]`. 파일을 주면(crates/server 기준 경로) 그 파일만, 안 주면 web/src · tests/web · tests/e2e 전부.
// 시험(../tests)도 보려고 crates/server 에서 돈다(Oxlint는 `..` 경로를 받지 않는다). 그 자리에서는 tsgolint 를 찾지 못해
// OXLINT_TSGOLINT_PATH 로 알려 준다. 설정(JSON)에는 주석을 둘 수 없어 규칙의 까닭을 여기에 적는다:
// - 실행 코드(src): typescript-eslint recommendedTypeChecked 와 같은 규칙 + HTML 글 넣기 · 브라우저 저장소 · 글로 코드 실행 금지.
//   켜지 않은 것(결정 23): no-unsafe-*(three 값이 모두 any) · no-base-to-string(서버 JSON 을 String() 으로) · no-var(설정 화면의 var).
// - any 는 web/src/loose.ts 의 별칭(Obj · Data) 하나에만 허락한다.
// - 시험(tests/web · tests/e2e): 느슨한 묶음 — 기다리지 않은 · 잘못 넘긴 Promise 와 느슨한 같음만 본다.
// 검사를 끄는 주석(oxlint-disable · eslint-disable)은 쓰지 않는다 — 검사기 9번이 잡는다. 규칙이 틀렸으면 멈춰 알린다.
import { spawnSync } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const exe = process.platform === "win32" ? "tsgolint.exe" : "tsgolint";
const modules = join(here, "node_modules");
const tsgolint = join(modules, "@oxlint-tsgolint", `${process.platform}-${process.arch}`, exe);
const oxlint = join(modules, "oxlint", "bin", "oxlint");
const files = process.argv.slice(2);
const args = [
  oxlint,
  "-c",
  "web/.oxlintrc.json",
  "--type-aware",
  "--max-warnings",
  "0",
  ...(files.length > 0 ? files : ["web/src", "tests/web", "tests/e2e"]),
];
const r = spawnSync(process.execPath, args, {
  cwd: join(here, ".."),
  stdio: "inherit",
  env: { ...process.env, OXLINT_TSGOLINT_PATH: tsgolint },
});
process.exit(r.status ?? 1);

