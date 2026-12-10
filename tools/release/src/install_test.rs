//! 설치 스크립트(install.sh · install.ps1) 시험(옛 `scripts/test-install.sh`, 결정 27). 네트워크를 쓰지 않고 임시 폴더만 쓴다.
//! 가짜 릴리스 묶음(작은 가짜 실행 파일 + .sha256)을 만들어 install.sh가 깔고 · 거절하고 · 지우는지 본다.
//!
//!   cargo rel test-install
//!   `INSTALL_SH=dash cargo rel test-install`   (install.sh를 다른 POSIX 셸로 돌려 본다)
//!
//! install.sh는 POSIX 셸 스크립트라 윈도에서는 그 시험을 건너뛰고 install.ps1 시험만 한다(PD10).

mod cases;
mod ps1;

use std::path::{Path, PathBuf};

use crate::core::args::Args;
use crate::core::proc::{Cmd, Output, have, self_exe};
use crate::core::{Repo, util};

/// 시험 하나하나의 결과를 찍고 실패를 모은다.
pub struct T {
    pub root: PathBuf,
    /// 임시 폴더(끝나면 지운다).
    pub t: PathBuf,
    pub fail: bool,
    pub out: String,
    pub code: i32,
}

impl T {
    pub fn ok(&self, s: &str) {
        let _ = self;
        println!("✓ {s}");
    }

    pub fn bad(&mut self, s: &str) {
        println!("✗ {s}");
        self.fail = true;
    }

    pub fn has(&self, s: &str) -> bool {
        self.out.contains(s)
    }

    /// 출력 끝 8줄을 들여 쓴다.
    pub fn show(&self) {
        let lines: Vec<&str> = self.out.lines().collect();
        for l in &lines[lines.len().saturating_sub(8)..] {
            println!("    {l}");
        }
    }

    /// 맞으면 ✓, 아니면 ✗와 출력 끝.
    pub fn check(&mut self, pass: bool, good: &str, bad: &str) {
        if pass {
            self.ok(good);
        } else {
            self.bad(&format!("{bad} (종료 {})", self.code));
            self.show();
        }
    }

    pub fn p(&self, rel: &str) -> PathBuf {
        self.t.join(rel)
    }

    pub fn take(&mut self, o: &Output) {
        self.out = o.stdout.trim_end_matches('\n').to_string();
        self.code = o.code;
    }

    /// install.sh를 깨끗한 환경으로(`env -i`) 돌린다. `extra`는 덮어쓸 환경.
    pub fn inst(&mut self, home: &Path, args: &[&str], extra: &[(&str, &str)], tty: Option<&Path>) {
        let _ = std::fs::create_dir_all(home);
        let sh = std::env::var("INSTALL_SH")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "sh".into());
        let lang = std::env::var("LANG")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "C.UTF-8".into());
        let no_tty = self.p("no-tty");
        let mut c = Cmd::new(&sh)
            .clear_env()
            .env("HOME", &home.to_string_lossy())
            .env(
                "PATH",
                &format!("{}:/usr/bin:/bin", self.p("fakebin").display()),
            )
            .env("TMPDIR", &self.t.to_string_lossy())
            .env("LANG", &lang)
            .env("PRICE_INHA_OS", "Linux")
            .env("PRICE_INHA_ARCH", "x86_64")
            .env("PRICE_INHA_TTY", &tty.unwrap_or(&no_tty).to_string_lossy());
        for (k, v) in extra {
            c = c.env(k, v);
        }
        let o = c
            .arg(self.root.join("install.sh").to_string_lossy())
            .args(args.iter().copied())
            .run_merged();
        self.take(&o);
    }
}

/// 폴더가 비었거나 없는가(`ls -A`가 빈가).
#[must_use]
pub fn empty(d: &Path) -> bool {
    std::fs::read_dir(d).map_or(true, |mut r| r.next().is_none())
}

#[cfg(unix)]
pub fn chmod_x(p: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755));
}

#[cfg(not(unix))]
pub fn chmod_x(_p: &Path) {}

/// 가짜 릴리스 묶음: `<dir>/price-inha-<판>-linux-x86_64.tar.gz`와 `.sha256`. 묶음 경로를 돌려준다.
pub fn make_release(dir: &Path, ver: &str, body: Option<&str>) -> Result<PathBuf, String> {
    let name = format!("price-inha-{ver}-linux-x86_64");
    let sd = dir.join("stage").join(&name);
    std::fs::create_dir_all(&sd).map_err(|e| e.to_string())?;
    let v = ver.trim_start_matches('v');
    let fake = format!(
        "#!/bin/sh\ncase \"$1\" in\n  --version) echo \"price-inha {v}\" ;;\n  *) echo \"가짜 $*\" ;;\nesac"
    );
    let exe = sd.join("price-inha");
    util::write(&exe, &format!("{}\n", body.unwrap_or(&fake)))?;
    chmod_x(&exe);
    util::write(&sd.join("LICENSE"), "가짜 라이선스\n")?;
    let tgz = dir.join(format!("{name}.tar.gz"));
    let o = Cmd::new("tar")
        .env("COPYFILE_DISABLE", "1")
        .arg("-czf")
        .arg(tgz.to_string_lossy())
        .arg("-C")
        .arg(dir.join("stage").to_string_lossy())
        .arg(&name)
        .run();
    if !o.ok() {
        return Err(format!("tar: {}", o.combined().trim()));
    }
    util::write(
        &dir.join(format!("{name}.tar.gz.sha256")),
        &util::sha256_line(&tgz)?,
    )?;
    Ok(tgz)
}

/// 네트워크 차단: 받는 도구를 부르면 기록만 하고 실패하는 가짜를 PATH 앞에 둔다.
fn fake_net(t: &Path) -> Result<(), String> {
    for tool in ["curl", "wget", "git"] {
        let p = t.join("fakebin").join(tool);
        util::write(
            &p,
            &format!(
                "#!/bin/sh\necho \"{tool} $*\" >> \"{}/net.log\"\nexit 1\n",
                t.display()
            ),
        )?;
        chmod_x(&p);
    }
    Ok(())
}

/// `cargo rel test-install`.
pub fn run(repo: &Repo, a: Args) -> i32 {
    if let Err(e) = a.rest() {
        eprintln!("{e}");
        return 2;
    }
    if !repo.path("install.sh").is_file() {
        println!("✗ install.sh 가 없다");
        return 1;
    }
    let tmp = match util::TempDir::new("pi-test-install") {
        Ok(t) => t,
        Err(e) => {
            println!("✗ {e}");
            return 1;
        }
    };
    let mut t = T {
        root: repo.root.clone(),
        t: tmp.path().to_path_buf(),
        fail: false,
        out: String::new(),
        code: 0,
    };
    if let Err(e) = fake_net(&t.t) {
        t.bad(&format!("가짜 네트워크 도구를 만들지 못했다: {e}"));
    }
    if cfg!(windows) {
        println!("- 참고: 윈도 — install.sh(POSIX 셸) 시험은 건너뛴다(install.ps1 시험만 한다)");
    } else if let Err(e) = cases::all(&mut t) {
        t.bad(&format!("가짜 묶음을 만들지 못했다: {e}"));
    }
    ps1::static_checks(&mut t);
    ps1::ps51_parses(&mut t);
    ps1::pwsh_runs(&mut t);
    release_dry(&mut t);
    if util::read(&t.p("net.log")).is_ok_and(|s| !s.is_empty()) {
        let log = util::read(&t.p("net.log"))
            .unwrap_or_default()
            .replace('\n', " ");
        t.bad(&format!("받는 도구를 불렀다(네트워크): {log}"));
    } else {
        t.ok("네트워크 도구(curl · wget · git)를 한 번도 부르지 않았다");
    }
    if have("shellcheck") {
        let o = Cmd::new("shellcheck")
            .cwd(&repo.root)
            .args(["-s", "sh", "install.sh"])
            .run_merged();
        if o.ok() {
            t.ok("shellcheck");
        } else {
            t.bad("shellcheck");
            println!(
                "{}",
                o.stdout.lines().take(40).collect::<Vec<_>>().join("\n")
            );
        }
    } else {
        println!("- 참고: shellcheck 가 없어 건너뛴다");
    }
    println!();
    println!(
        "{}",
        if t.fail {
            "설치 스크립트 시험 실패"
        } else {
            "설치 스크립트 시험 통과"
        }
    );
    i32::from(t.fail)
}

fn dist_list(root: &Path) -> String {
    let mut v: Vec<String> = std::fs::read_dir(root.join("dist"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v.join(" ")
}

fn me(root: &Path) -> Cmd {
    Cmd::new(&self_exe())
        .cwd(root)
        .env("PI_ROOT", &root.to_string_lossy())
}

/// 17 · 18 릴리스 명령의 dry-run: 계획과 안내만 보이고 아무것도 바꾸지 않는다.
fn release_dry(t: &mut T) {
    let root = t.root.clone();
    let before = dist_list(&root);
    let o = me(&root)
        .args(["release", "--target", "x86_64-pc-windows-gnu", "--dry-run"])
        .run_merged();
    t.take(&o);
    let pass = t.code == 0
        && [
            "windows-x86_64.zip",
            "price-inha.exe",
            "--target x86_64-pc-windows-gnu",
            "gh release create",
            "install.ps1",
        ]
        .iter()
        .all(|s| t.has(s))
        && before == dist_list(&root);
    t.check(
        pass,
        "cargo rel release --target x86_64-pc-windows-gnu --dry-run 은 .zip 계획과 올리기 안내만 보인다",
        "cargo rel release --target 윈도 --dry-run",
    );
    let state = || {
        let g = |a: &[&str]| crate::core::git::out(&root, a).unwrap_or_default();
        let toml = std::fs::read(root.join("Cargo.toml")).map_or_default(|b| util::sha256_hex(&b));
        format!(
            "{}\n{}\n{toml}",
            g(&["rev-parse", "HEAD"]),
            g(&["tag", "--list", "v9.9.9"])
        )
    };
    let before = state();
    let o = me(&root)
        .args(["release-all", "9.9.9", "--dry-run"])
        .run_merged();
    t.take(&o);
    let want = [
        "1. 확인",
        "릴리스 워크플로(다섯 대상)",
        "push는 릴리스 앞 검사 뒤",
        "3b. 판 올리기 push",
        "4. 태그 push",
        "[dry-run] git tag v9.9.9",
        "5. 릴리스 워크플로",
        "gh run watch",
        "6. 공개 주소로 받아 확인",
    ];
    let pass = t.code == 0 && want.iter().all(|s| t.has(s)) && before == state();
    t.check(
        pass,
        "cargo rel release-all --dry-run 은 여섯 단계와 다섯 대상 계획만 보이고 아무것도 바꾸지 않는다",
        "cargo rel release-all --dry-run",
    );
    let o = me(&root)
        .args(["release-all", "1.2", "--dry-run"])
        .run_merged();
    t.take(&o);
    let pass = t.code != 0 && t.has("숫자.숫자.숫자");
    t.check(
        pass,
        "cargo rel release-all 은 모양이 틀린 판을 거절한다",
        "cargo rel release-all 틀린 판",
    );
    let o = me(&root)
        .args(["release", "--target", "sparc-unknown-none", "--dry-run"])
        .run_merged();
    t.take(&o);
    let pass = t.code != 0 && t.has("모르는 대상");
    t.check(
        pass,
        "cargo rel release 는 모르는 대상을 거절한다",
        "cargo rel release 모르는 대상",
    );
}
