//! 설치 시험의 나머지: install.ps1(윈도) 정적 확인 · pwsh 로 실제로 돌리기 · release --dry-run · shellcheck.

use super::T;
use crate::common::say;
use crate::release::tools::{has_cmd, which};
use regex::RegexBuilder;
use sha2::{Digest, Sha256};
use std::process::{Command, Stdio};

/// 15: install.ps1 정적 확인 — https 만 · 해시 확인 뒤에만 놓기 · iex 창을 닫는 exit 없음 · 관리자 · 소스 짓기 · 비밀 묻기 없음.
pub(crate) fn static_checks(x: &mut T) {
    let Ok(ps1) = std::fs::read_to_string(x.root.join("install.ps1")) else {
        x.bad("install.ps1 이 없다");
        return;
    };
    let ps1 = ps1.replace("\r\n", "\n");
    let code_lines: Vec<&str> = ps1
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect();
    let line_of = |pat: &str| ps1.lines().position(|l| l.contains(pat)).map(|i| i + 1);
    let (sha_at, place_at) = (
        line_of("Assert-Sha256 $archive"),
        line_of("Install-Binary $exe"),
    );
    if !ps1.contains("http://") && ps1.contains("StartsWith('https://')") {
        x.ok("install.ps1 은 https 주소만 받는다");
    } else {
        x.bad("install.ps1 에 http 주소가 있거나 https 검사가 없다");
    }
    match (sha_at, place_at) {
        (Some(s), Some(p)) if s < p && ps1.contains("Get-FileHash -Algorithm SHA256") => {
            x.ok("install.ps1 은 SHA-256 을 확인한 뒤에만 놓는다");
        }
        _ => {
            let f = |v: Option<usize>| v.map_or("없음".to_string(), |n| n.to_string());
            x.bad(&format!(
                "install.ps1 의 해시 확인 · 놓기 차례 (확인 {}, 놓기 {})",
                f(sha_at),
                f(place_at)
            ));
        }
    }
    let exit_rx = regex::Regex::new(r"\bexit\b").ok();
    let bare_exit = code_lines
        .iter()
        .any(|l| exit_rx.as_ref().is_some_and(|r| r.is_match(l)) && !l.contains("AsFile"));
    if !bare_exit {
        x.ok("install.ps1 은 파일로 돌 때만 exit 한다 (iex 창을 닫지 않는다)");
    } else {
        x.bad("install.ps1 에 가드 없는 exit 가 있다");
    }
    let banned = RegexBuilder::new(r"RunAs|cargo |Invoke-Expression|\biex\b|AsSecureString")
        .case_insensitive(true)
        .build()
        .ok();
    if !code_lines
        .iter()
        .any(|l| banned.as_ref().is_some_and(|r| r.is_match(l)))
    {
        x.ok(
            "install.ps1 은 관리자 권한 · 소스 짓기 · 남의 스크립트 실행 · 비밀 묻기를 하지 않는다",
        );
    } else {
        x.bad("install.ps1 에 금지한 것(RunAs · cargo · iex · AsSecureString)이 있다");
    }
    if ps1.contains("SetEnvironmentVariable('Path', $next, 'User')")
        && ps1.contains("NoPathUpdate")
        && ps1.contains("아직 올라온 릴리스가 없습니다")
    {
        x.ok("install.ps1 은 사용자 PATH 에만 더하고(-NoPathUpdate) 릴리스가 없으면 소스로 짓지 않고 안내한다");
    } else {
        x.bad("install.ps1 의 사용자 PATH · 릴리스 없음 안내");
    }
}

/// 16 의 셸 글: pwsh 로 install.ps1 을 가짜 묶음으로 돌린다(-DryRun · 해시 틀림 · 해시 파일 없음 · http).
const PWSH: &str = r#"fail=0
ok()  { printf '✓ %s\n' "$*"; }
bad() { printf '✗ %s\n' "$*"; fail=1; }
has() { case "$out" in *"$1"*) return 0 ;; *) return 1 ;; esac; }
show() { printf '%s\n' "$out" | sed 's/^/    /' | tail -8; }
ps1="$1"
wz="$t/win"; wn="price-inha-v9.9.9-windows-x86_64"
mkdir -p "$wz/stage/$wn" "$wz/la"
printf 'fake\n' > "$wz/stage/$wn/price-inha.exe"
(cd "$wz/stage" && zip -qr "$wz/$wn.zip" "$wn")
(cd "$wz" && { sha256sum "$wn.zip" 2>/dev/null || shasum -a 256 "$wn.zip"; } > "$wn.zip.sha256")
ps_run() { out=$(env -i HOME="$wz" PATH="$t/fakebin:$PATH" LOCALAPPDATA="$wz/la" USERPROFILE="$wz" TMPDIR="$t" \
  pwsh -NoProfile -NonInteractive -File "$ps1" "$@" </dev/null 2>&1); code=$?; }
ps_run -From "$wz/$wn.zip" -Prefix "$wz/p1" -DryRun
if [ "$code" -eq 0 ] && has "[dry-run]" && [ ! -e "$wz/p1" ]; then ok "pwsh: install.ps1 -DryRun 은 아무것도 쓰지 않는다"
else bad "pwsh: install.ps1 -DryRun (종료 $code)"; show; fi
cp "$wz/$wn.zip.sha256" "$wz/good.sha256"
printf '%064d  %s\n' 0 "$wn.zip" > "$wz/$wn.zip.sha256"
ps_run -From "$wz/$wn.zip" -Prefix "$wz/p2" -NoSetup -NoPathUpdate
if [ "$code" -ne 0 ] && has "SHA-256 이 맞지 않는다" && [ ! -e "$wz/p2/price-inha.exe" ]; then ok "pwsh: install.ps1 은 sha256 이 틀리면 깔지 않는다"
else bad "pwsh: install.ps1 sha256 틀림 (종료 $code)"; show; fi
rm -f "$wz/$wn.zip.sha256"
ps_run -From "$wz/$wn.zip" -Prefix "$wz/p3" -NoSetup -NoPathUpdate
if [ "$code" -ne 0 ] && has "체크섬 파일이 없다" && [ ! -e "$wz/p3" ]; then ok "pwsh: install.ps1 은 sha256 파일이 없으면 깔지 않는다"
else bad "pwsh: install.ps1 sha256 없음 (종료 $code)"; show; fi
ps_run -From "http://example.invalid/$wn.zip" -Prefix "$wz/p4" -NoSetup -NoPathUpdate
if [ "$code" -ne 0 ] && has "https 주소만" && [ ! -e "$wz/p4" ]; then ok "pwsh: install.ps1 은 http 주소를 거절한다"
else bad "pwsh: install.ps1 http (종료 $code)"; show; fi
exit $fail"#;

/// 16: pwsh 가 있으면 install.ps1 을 실제로 돌려 본다.
pub(crate) fn pwsh_cases(x: &mut T) {
    let ps1 = x.root.join("install.ps1");
    if x.bash.is_none() || !has_cmd("pwsh") || !has_cmd("zip") || !ps1.is_file() {
        say(
            "- 참고: pwsh 없음 — install.ps1 을 실제로 돌려 보는 시험은 건너뛴다(정적 확인만 했다)",
        );
        return;
    }
    let p = super::posix(&x.bash, &ps1);
    let (code, o) = x.sh(PWSH, &[&p], &[]);
    say(o.trim_end_matches('\n'));
    if code != 0 {
        x.fail = true;
    }
}

/// 같은 실행 파일의 하위 명령을 돌려 (끝 코드, 표준 출력 + 오류).
fn xtask(x: &T, args: &[&str]) -> (i32, String) {
    let (prog, mut full): (String, Vec<String>) = if crate::release::tools::legacy() {
        let bash = which("bash")
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "bash".to_string());
        (
            bash,
            vec![format!(
                "scripts/{}.sh",
                args.first().copied().unwrap_or("")
            )],
        )
    } else {
        let exe = std::env::current_exe()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        (exe, vec![args.first().copied().unwrap_or("").to_string()])
    };
    full.extend(args.iter().skip(1).map(|s| s.to_string()));
    match Command::new(prog)
        .args(&full)
        .current_dir(&x.root)
        .stdin(Stdio::null())
        .output()
    {
        Ok(o) => {
            let mut s = String::from_utf8_lossy(&o.stdout).into_owned();
            s.push_str(&String::from_utf8_lossy(&o.stderr));
            (o.status.code().unwrap_or(1), s.replace("\r\n", "\n"))
        }
        Err(e) => (127, e.to_string()),
    }
}

fn dist_names(x: &T) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(x.root.join("dist"))
        .map(|r| {
            r.filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

fn repo_marks(x: &T) -> String {
    let git = |a: &[&str]| {
        Command::new("git")
            .args(a)
            .current_dir(&x.root)
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default()
    };
    let cargo = std::fs::read(x.root.join("Cargo.toml"))
        .map(|b| hex::encode(Sha256::digest(&b)))
        .unwrap_or_default();
    format!(
        "{}{}{cargo}",
        git(&["rev-parse", "HEAD"]),
        git(&["tag", "--list", "v9.9.9"])
    )
}

/// 17~18: release --target 윈도 --dry-run · release-all --dry-run · 틀린 판 · 모르는 대상.
pub(crate) fn release_cases(x: &mut T) {
    let before = dist_names(x);
    let (code, o) = xtask(
        x,
        &["release", "--target", "x86_64-pc-windows-gnu", "--dry-run"],
    );
    (x.code, x.out) = (code, o);
    let c = code == 0
        && [
            "windows-x86_64.zip",
            "price-inha.exe",
            "--target x86_64-pc-windows-gnu",
            "gh release create",
            "install.ps1",
        ]
        .iter()
        .all(|s| x.has(s))
        && before == dist_names(x);
    x.judge(
        c,
        "release --target x86_64-pc-windows-gnu --dry-run 은 .zip 계획과 올리기 안내만 보인다",
        "release --target 윈도 --dry-run",
    );
    let before = repo_marks(x);
    let (code, o) = xtask(x, &["release-all", "9.9.9", "--dry-run"]);
    (x.code, x.out) = (code, o);
    let want = [
        "1. 확인",
        "4. 다섯 대상 빌드",
        "x86_64-pc-windows-gnu",
        "aarch64-unknown-linux-gnu",
        "[dry-run] git tag v9.9.9",
        "[dry-run] gh release create v9.9.9",
        "6. 공개 주소로 받아 확인",
    ];
    let c = code == 0 && want.iter().all(|s| x.has(s)) && before == repo_marks(x);
    x.judge(
        c,
        "release-all --dry-run 은 여섯 단계와 다섯 대상 계획만 보이고 아무것도 바꾸지 않는다",
        "release-all --dry-run",
    );
    (x.code, x.out) = xtask(x, &["release-all", "1.2", "--dry-run"]);
    let c = x.code != 0 && x.has("숫자.숫자.숫자");
    x.judge(
        c,
        "release-all 은 모양이 틀린 판을 거절한다",
        "release-all 틀린 판",
    );
    (x.code, x.out) = xtask(
        x,
        &["release", "--target", "sparc-unknown-none", "--dry-run"],
    );
    let c = x.code != 0 && x.has("모르는 대상");
    x.judge(
        c,
        "release 는 모르는 대상을 거절한다",
        "release 모르는 대상",
    );
}

/// shellcheck (있을 때만). install.sh 와, 아직 남아 있으면 옛 셸 스크립트.
pub(crate) fn shellcheck(x: &mut T) {
    if !has_cmd("shellcheck") {
        say("- 참고: shellcheck 가 없어 건너뛴다");
        return;
    }
    let mut runs: Vec<Vec<String>> = vec![vec!["-s".into(), "sh".into(), "install.sh".into()]];
    let old: Vec<String> = ["scripts/release.sh", "scripts/test-install.sh"]
        .iter()
        .filter(|p| x.root.join(p).is_file())
        .map(|p| p.to_string())
        .collect();
    if !old.is_empty() {
        runs.push(old);
    }
    let mut text = String::new();
    let mut ok = true;
    for args in runs {
        match Command::new("shellcheck")
            .args(&args)
            .current_dir(&x.root)
            .output()
        {
            Ok(o) => {
                text.push_str(&String::from_utf8_lossy(&o.stdout));
                text.push_str(&String::from_utf8_lossy(&o.stderr));
                if !o.status.success() {
                    ok = false;
                    break;
                }
            }
            Err(_) => {
                ok = false;
                break;
            }
        }
    }
    if ok {
        x.ok("shellcheck");
    } else {
        x.bad("shellcheck");
        for l in text.lines().take(40) {
            say(l);
        }
    }
}
