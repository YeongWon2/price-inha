//! 설치 스크립트 시험 (옛 `scripts/test-install.sh`, 결정 27 · 38). 네트워크를 쓰지 않고, 임시 폴더만 쓴다.
//! 가짜 릴리스 묶음(작은 가짜 실행 파일 + .sha256)을 만들어 install.sh 가 깔고 · 거절하고 · 지우는지 본다.
//! install.sh 는 사용자 컴퓨터에서 도는 POSIX 셸 스크립트라 bash(윈도는 Git Bash)로 돌린다 — 없으면 그 시험은 건너뛴다.
//!   cargo xtask test-install
//!   INSTALL_SH=dash cargo xtask test-install   (install.sh 를 다른 POSIX 셸로 돌려 본다)

mod more;
mod ps1;

use crate::common::say;
use crate::release::tools::which;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// bash 쪽 도움 함수(옛 시험과 같은 inst_run · make_release). $T · $INST 를 받는다.
const PRELUDE: &str = r#"t="$T"; inst="$INST"
make_release() {
  local dir="$1" ver="$2" body="${3:-}" name="price-inha-$2-linux-x86_64"
  mkdir -p "$dir/stage/$name"
  if [ -z "$body" ]; then
    body=$(printf '#!/bin/sh\ncase "$1" in\n  --version) echo "price-inha %s" ;;\n  *) echo "가짜 $*" ;;\nesac\n' "${ver#v}")
  fi
  printf '%s\n' "$body" > "$dir/stage/$name/price-inha"
  chmod 755 "$dir/stage/$name/price-inha"
  echo "가짜 라이선스" > "$dir/stage/$name/LICENSE"
  tar -czf "$dir/$name.tar.gz" -C "$dir/stage" "$name"
  (cd "$dir" && { sha256sum "$name.tar.gz" 2>/dev/null || shasum -a 256 "$name.tar.gz"; } > "$name.tar.gz.sha256")
  printf '%s' "$dir/$name.tar.gz"
}
inst_run() {
  local home="$1"; shift
  mkdir -p "$home"
  out=$(env -i HOME="$home" PATH="$t/fakebin:/usr/bin:/bin" TMPDIR="$t" LANG="${LANG:-C.UTF-8}" \
    PRICE_INHA_OS=Linux PRICE_INHA_ARCH=x86_64 PRICE_INHA_TTY="${TTY_FILE:-$t/no-tty}" ${EXTRA_ENV:+"$EXTRA_ENV"} \
    "${INSTALL_SH:-sh}" "$inst" "$@" </dev/null 2>&1)
  code=$?
}
"#;

/// 시험 한 벌: bash · 임시 폴더(셸 경로 · 이 컴퓨터 경로) · 결과.
pub(crate) struct T {
    bash: Option<PathBuf>,
    root: PathBuf,
    /// 셸이 보는 임시 폴더 경로
    t: String,
    /// 이 프로그램이 보는 임시 폴더 경로
    tn: PathBuf,
    inst: String,
    fail: bool,
    /// 마지막 설치 실행의 출력 · 끝 코드
    out: String,
    code: i32,
}

impl T {
    fn ok(&self, msg: &str) {
        say(&format!("✓ {msg}"));
    }

    fn bad(&mut self, msg: &str) {
        say(&format!("✗ {msg}"));
        self.fail = true;
    }

    /// 마지막 출력의 끝 8줄을 들여 보인다.
    fn show(&self) {
        let lines: Vec<String> = self.out.lines().map(|l| format!("    {l}")).collect();
        for l in lines.iter().skip(lines.len().saturating_sub(8)) {
            say(l);
        }
    }

    fn has(&self, s: &str) -> bool {
        self.out.contains(s)
    }

    /// 판정 하나: 맞으면 ✓, 아니면 ✗ 와 출력 끝.
    fn judge(&mut self, cond: bool, good: &str, badmsg: &str) {
        if cond {
            self.ok(good);
        } else {
            let m = format!("{badmsg} (종료 {})", self.code);
            self.bad(&m);
            self.show();
        }
    }

    /// bash 로 글을 돌려 (끝 코드, 표준 출력 + 오류). 인자는 $1 … 로 받는다.
    pub(crate) fn sh(&self, script: &str, args: &[&str], env: &[(&str, &str)]) -> (i32, String) {
        let Some(bash) = &self.bash else {
            return (127, String::new());
        };
        let full = format!("{PRELUDE}\n{{\n{script}\n}} 2>&1");
        let mut c = Command::new(bash);
        c.arg("-c")
            .arg(full)
            .arg("x")
            .args(args)
            .current_dir(&self.root)
            .stdin(Stdio::null());
        c.env("T", &self.t).env("INST", &self.inst);
        for (k, v) in env {
            c.env(k, v);
        }
        match c.output() {
            Ok(o) => (
                o.status.code().unwrap_or(1),
                String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"),
            ),
            Err(_) => (127, String::new()),
        }
    }

    /// install.sh 를 돌린다(옛 inst_run). 결과는 self.out · self.code.
    fn inst_run(&mut self, extra: &str, tty: &str, args: &[&str]) {
        let mut env = Vec::new();
        if !extra.is_empty() {
            env.push(("EXTRA_ENV", extra));
        }
        if !tty.is_empty() {
            env.push(("TTY_FILE", tty));
        }
        let (_, o) = self.sh(
            r#"inst_run "$@"; printf '%s' "$out"; printf '\n@@%s' "$code""#,
            args,
            &env,
        );
        let (body, code) = o.rsplit_once("\n@@").unwrap_or((o.as_str(), "1"));
        self.out = body.to_string();
        self.code = code.trim().parse().unwrap_or(1);
    }

    /// 가짜 릴리스 묶음을 만들고 그 셸 경로를 돌려준다.
    fn make_release(&self, dir: &str, ver: &str, body: &str) -> String {
        let d = format!("{}/{dir}", self.t);
        self.sh(r#"make_release "$@""#, &[&d, ver, body], &[]).1
    }

    /// 셸 경로(임시 폴더 아래) → 이 프로그램이 보는 경로.
    fn native(&self, p: &str) -> PathBuf {
        match p.strip_prefix(&self.t) {
            Some(rest) => self.tn.join(rest.trim_start_matches('/')),
            None => PathBuf::from(p),
        }
    }

    /// 셸에서 실행할 수 있는 파일인가.
    fn exec_ok(&self, p: &str) -> bool {
        self.sh(r#"[ -x "$1" ]"#, &[p], &[]).0 == 0
    }

    /// 폴더가 비었는가(없어도 빈 것으로 본다).
    fn empty_dir(&self, p: &str) -> bool {
        std::fs::read_dir(self.native(p))
            .map(|mut r| r.next().is_none())
            .unwrap_or(true)
    }

    fn exists(&self, p: &str) -> bool {
        self.native(p).exists()
    }
}

/// 임시 폴더를 셸에서 만든다(셸 경로, 이 컴퓨터 경로).
fn make_temp(bash: &Option<PathBuf>, root: &Path) -> (String, PathBuf) {
    if let Some(b) = bash {
        let script = r#"t=$(mktemp -d "${TMPDIR:-/tmp}/pi-test-install.XXXXXX") && echo "$t" && { cygpath -m "$t" 2>/dev/null || echo "$t"; }"#;
        if let Ok(o) = Command::new(b)
            .arg("-c")
            .arg(script)
            .current_dir(root)
            .output()
        {
            let text = String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n");
            let mut it = text.lines();
            if let (Some(t), Some(n)) = (it.next(), it.next()) {
                return (t.to_string(), PathBuf::from(n));
            }
        }
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let p = std::env::temp_dir().join(format!("pi-test-install.{}{nanos}", std::process::id()));
    let _ = std::fs::create_dir_all(&p); // 끝에 main 이 지운다
    (p.to_string_lossy().replace('\\', "/"), p)
}

/// 셸 경로로(윈도는 cygpath -u).
fn posix(bash: &Option<PathBuf>, p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    if cfg!(windows)
        && let Some(b) = bash
        && let Ok(o) = Command::new(b)
            .arg("-c")
            .arg("cygpath -u \"$1\"")
            .arg("x")
            .arg(&s)
            .output()
    {
        let u = String::from_utf8_lossy(&o.stdout).trim().to_string();
        if !u.is_empty() {
            return u;
        }
    }
    s
}

/// 명령 입구. 종료 코드를 돌려준다.
pub fn main(_args: &[String]) -> i32 {
    let root = crate::pipeline::root();
    if !root.join("install.sh").is_file() {
        say("✗ install.sh 가 없다");
        return 1;
    }
    let bash = which("bash");
    let (t, tn) = make_temp(&bash, &root);
    let inst = posix(&bash, &root.join("install.sh"));
    let mut x = T {
        bash,
        root,
        t,
        tn,
        inst,
        fail: false,
        out: String::new(),
        code: 0,
    };
    if x.bash.is_some() {
        sh_cases(&mut x);
    } else {
        say("- 참고: bash(윈도는 Git Bash)가 없어 install.sh 를 돌려 보는 시험은 건너뛴다");
    }
    ps1::static_checks(&mut x);
    ps1::pwsh_cases(&mut x);
    ps1::release_cases(&mut x);
    if x.bash.is_some() {
        let log = std::fs::read_to_string(x.tn.join("net.log")).unwrap_or_default();
        if log.is_empty() {
            x.ok("네트워크 도구(curl · wget · git)를 한 번도 부르지 않았다");
        } else {
            let m = format!("받는 도구를 불렀다(네트워크): {}", log.replace('\n', " "));
            x.bad(&m);
        }
    }
    ps1::shellcheck(&mut x);
    let _ = std::fs::remove_dir_all(&x.tn);
    say("");
    say(if x.fail {
        "설치 스크립트 시험 실패"
    } else {
        "설치 스크립트 시험 통과"
    });
    i32::from(x.fail)
}

/// 1~14: install.sh 를 가짜 묶음으로 돌린다.
fn sh_cases(x: &mut T) {
    // 네트워크 차단: 받는 도구를 부르면 기록만 하고 실패하는 가짜를 PATH 앞에 둔다.
    x.sh(
        r#"mkdir -p "$t/fakebin"; for tool in curl wget git; do printf '#!/bin/sh\necho "%s $*" >> "%s/net.log"\nexit 1\n' "$tool" "$t" > "$t/fakebin/$tool"; chmod 755 "$t/fakebin/$tool"; done"#,
        &[],
        &[],
    );
    let t = x.t.clone();
    let rel = x.make_release("r1", "v9.9.9", "");
    let (h, p) = (format!("{t}/h1"), format!("{t}/p1"));
    x.inst_run("", "", &[&h, "--from", &rel, "--prefix", &p]);
    let bin = format!("{p}/price-inha");
    let ver = x.sh(r#""$1" --version"#, &[&bin], &[]).1;
    let c = x.code == 0
        && x.exec_ok(&bin)
        && ver.trim_end_matches('\n') == "price-inha 9.9.9"
        && x.has("SHA-256 확인")
        && x.has("price-inha setup");
    x.judge(
        c,
        "로컬 묶음 --from 으로 깔린다 (sha256 확인 · setup 안내)",
        "로컬 묶음 --from 으로 깔린다",
    );
    if x.has("PATH 에 없다") && x.has(&format!("export PATH=\"{p}:")) {
        x.ok("PATH 에 없으면 넣는 법만 안내한다");
    } else {
        x.bad("PATH 에 없으면 넣는 법만 안내한다");
        x.show();
    }
    if x.empty_dir(&h) {
        x.ok("홈에 아무것도 쓰지 않는다 (셸 설정 파일 · 보관 폴더)");
    } else {
        let names: Vec<String> = std::fs::read_dir(x.native(&h))
            .map(|r| {
                r.filter_map(Result::ok)
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        x.bad(&format!("홈에 무언가 썼다: {}", names.join("\n")));
    }
    x.inst_run("", "", &[&h, "--from", &rel, "--prefix", &p, "--no-setup"]);
    let c = x.code == 0 && x.exec_ok(&format!("{p}/price-inha.prev"));
    x.judge(
        c,
        "다시 깔면 앞 실행 파일을 price-inha.prev 로 남긴다",
        "다시 깔기",
    );
    sh_reject_cases(x, &t);
    more::sh_more_cases(x, &t, &rel, &h, &p);
}

/// 3~7: 거절하는 경우와 --dry-run.
fn sh_reject_cases(x: &mut T, t: &str) {
    let r2 = x.make_release("r2", "v9.9.9", "");
    let base = r2.rsplit('/').next().unwrap_or("").to_string();
    let _ = std::fs::write(
        x.native(&format!("{r2}.sha256")),
        format!("{}  {base}\n", "0".repeat(64)),
    );
    x.inst_run(
        "",
        "",
        &[
            &format!("{t}/h3"),
            "--from",
            &r2,
            "--prefix",
            &format!("{t}/p3"),
            "--no-setup",
        ],
    );
    let c =
        x.code != 0 && !x.exists(&format!("{t}/p3/price-inha")) && x.has("SHA-256 이 맞지 않는다");
    x.judge(
        c,
        "sha256 이 틀리면 깔지 않는다",
        "sha256 이 틀리면 깔지 않는다",
    );

    let r4 = x.make_release("r4", "v9.9.9", "");
    let _ = std::fs::remove_file(x.native(&format!("{r4}.sha256")));
    x.inst_run(
        "",
        "",
        &[
            &format!("{t}/h4"),
            "--from",
            &r4,
            "--prefix",
            &format!("{t}/p4"),
            "--no-setup",
        ],
    );
    let c = x.code != 0 && !x.exists(&format!("{t}/p4/price-inha")) && x.has("체크섬 파일이 없다");
    x.judge(
        c,
        "sha256 파일이 없으면 깔지 않는다",
        "sha256 파일이 없으면 깔지 않는다",
    );

    let r5 = x.make_release("r5", "v9.9.9", "");
    let sp = x.native(&format!("{r5}.sha256"));
    let s = std::fs::read_to_string(&sp).unwrap_or_default();
    let _ = std::fs::write(&sp, s.replace("price-inha-v9.9.9", "price-inha-v1.0.0"));
    x.inst_run(
        "",
        "",
        &[
            &format!("{t}/h5"),
            "--from",
            &r5,
            "--prefix",
            &format!("{t}/p5"),
            "--no-setup",
        ],
    );
    let c = x.code != 0 && !x.exists(&format!("{t}/p5/price-inha")) && x.has("다른 묶음");
    x.judge(
        c,
        "다른 묶음 이름의 sha256 이면 깔지 않는다",
        "다른 묶음 이름의 sha256",
    );

    sh_reject_more(x, t);
}

/// 6~7: 돌지 않는 실행 파일 · --dry-run.
fn sh_reject_more(x: &mut T, t: &str) {
    let r6 = x.make_release("r6", "v9.9.9", "#!/bin/sh\nexit 1");
    x.inst_run(
        "",
        "",
        &[
            &format!("{t}/h6"),
            "--from",
            &r6,
            "--prefix",
            &format!("{t}/p6"),
            "--no-setup",
        ],
    );
    let c = x.code != 0 && !x.exists(&format!("{t}/p6/price-inha")) && x.has("돌지 않는다");
    x.judge(
        c,
        "돌지 않는 실행 파일은 놓지 않는다",
        "돌지 않는 실행 파일",
    );

    let rel = format!("{t}/r1/price-inha-v9.9.9-linux-x86_64.tar.gz");
    x.inst_run(
        "",
        "",
        &[
            &format!("{t}/h7"),
            "--from",
            &rel,
            "--prefix",
            &format!("{t}/p7"),
            "--dry-run",
        ],
    );
    let leftover = std::fs::read_dir(&x.tn)
        .map(|r| {
            r.filter_map(Result::ok).any(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("price-inha-install")
            })
        })
        .unwrap_or(false);
    let c = x.code == 0
        && !x.exists(&format!("{t}/p7"))
        && x.empty_dir(&format!("{t}/h7"))
        && x.has("[dry-run]")
        && !leftover;
    x.judge(
        c,
        "--dry-run 은 무엇을 할지만 보이고 아무것도 쓰지 않는다",
        "--dry-run",
    );
}
