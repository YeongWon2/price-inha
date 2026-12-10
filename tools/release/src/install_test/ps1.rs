//! install.ps1(윈도) 시험: 15 정적 확인 · 16 pwsh가 있으면 가짜 묶음으로 실제로 돌려 보기.

use regex::Regex;

use super::T;
use crate::core::proc::{Cmd, have};
use crate::core::util;

/// 15 https만 · 해시 확인 뒤에만 놓기 · iex 창을 닫는 exit 없음 · 관리자 · 소스 짓기 · 비밀 묻기 없음.
pub fn static_checks(t: &mut T) {
    let Ok(ps1) = util::read(&t.root.join("install.ps1")) else {
        t.bad("install.ps1 이 없다");
        return;
    };
    let code: Vec<&str> = ps1
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect();
    let at = |needle: &str| ps1.lines().position(|l| l.contains(needle)).map(|i| i + 1);
    if !ps1.contains("http://") && ps1.contains("StartsWith('https://')") {
        t.ok("install.ps1 은 https 주소만 받는다");
    } else {
        t.bad("install.ps1 에 http 주소가 있거나 https 검사가 없다");
    }
    let (sha_at, place_at) = (at("Assert-Sha256 $archive"), at("Install-Binary $exe"));
    match (sha_at, place_at) {
        (Some(s), Some(p)) if s < p && ps1.contains("Get-FileHash -Algorithm SHA256") => {
            t.ok("install.ps1 은 SHA-256 을 확인한 뒤에만 놓는다");
        }
        _ => {
            let f = |x: Option<usize>| x.map_or_else(|| "없음".to_string(), |n| n.to_string());
            t.bad(&format!(
                "install.ps1 의 해시 확인 · 놓기 차례 (확인 {}, 놓기 {})",
                f(sha_at),
                f(place_at)
            ));
        }
    }
    let exit = Regex::new(r"\bexit\b").ok();
    if code
        .iter()
        .any(|l| exit.as_ref().is_some_and(|r| r.is_match(l)) && !l.contains("AsFile"))
    {
        t.bad("install.ps1 에 가드 없는 exit 가 있다");
    } else {
        t.ok("install.ps1 은 파일로 돌 때만 exit 한다 (iex 창을 닫지 않는다)");
    }
    let banned = Regex::new(r"(?i)RunAs|cargo |Invoke-Expression|\biex\b|AsSecureString").ok();
    if code
        .iter()
        .any(|l| banned.as_ref().is_some_and(|r| r.is_match(l)))
    {
        t.bad("install.ps1 에 금지한 것(RunAs · cargo · iex · AsSecureString)이 있다");
    } else {
        t.ok(
            "install.ps1 은 관리자 권한 · 소스 짓기 · 남의 스크립트 실행 · 비밀 묻기를 하지 않는다",
        );
    }
    if ps1.contains("SetEnvironmentVariable('Path', $next, 'User')")
        && ps1.contains("NoPathUpdate")
        && ps1.contains("아직 올라온 릴리스가 없습니다")
    {
        t.ok("install.ps1 은 사용자 PATH 에만 더하고(-NoPathUpdate) 릴리스가 없으면 소스로 짓지 않고 안내한다");
    } else {
        t.bad("install.ps1 의 사용자 PATH · 릴리스 없음 안내");
    }
    // 윈도 PowerShell 5.1의 irm은 BOM을 글 앞에 남겨, BOM이 첫 문장이 되고 param 블록을 못 읽는다(결정 35).
    if std::fs::read(t.root.join("install.ps1")).is_ok_and(|b| b.starts_with(&[0xEF, 0xBB, 0xBF])) {
        t.bad("install.ps1 이 BOM 으로 시작한다 — irm 로 받으면 윈도 PowerShell 5.1 이 param 을 못 읽는다");
    } else {
        t.ok("install.ps1 은 BOM 없이 시작한다 (irm · iex 로 받아도 param 을 읽는다)");
    }
}

/// 윈도에서는 늘 있는 PowerShell 5.1로, irm이 넘기는 글 그대로(BOM째 UTF-8로 읽어) 파싱되는지 본다(결정 35).
pub fn ps51_parses(t: &mut T) {
    if !(cfg!(windows) && have("powershell")) {
        return;
    }
    let path = t
        .root
        .join("install.ps1")
        .to_string_lossy()
        .replace('\'', "''");
    let script = format!(
        "$s = [Text.Encoding]::UTF8.GetString([IO.File]::ReadAllBytes('{path}')); $e = $null; \
         $null = [System.Management.Automation.Language.Parser]::ParseInput($s, [ref]$null, [ref]$e); \
         $e | ForEach-Object {{ $_.Message }}; exit $e.Count"
    );
    let o = Cmd::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .run_merged();
    t.take(&o);
    let pass = t.code == 0;
    t.check(
        pass,
        "powershell 5.1: irm 로 받은 install.ps1 이 파싱된다",
        "powershell 5.1: install.ps1 파싱",
    );
}

/// 16 pwsh가 있으면 install.ps1을 가짜 묶음으로 실제로 돌려 본다(-DryRun · 해시 틀림 · 해시 파일 없음 · http).
pub fn pwsh_runs(t: &mut T) {
    let ps1 = t.root.join("install.ps1");
    if !(have("pwsh") && have("zip") && ps1.is_file()) {
        println!(
            "- 참고: pwsh 없음 — install.ps1 을 실제로 돌려 보는 시험은 건너뛴다(정적 확인만 했다)"
        );
        return;
    }
    let wz = t.p("win");
    let wn = "price-inha-v9.9.9-windows-x86_64";
    let zip = wz.join(format!("{wn}.zip"));
    let sha = wz.join(format!("{wn}.zip.sha256"));
    let made = util::write(&wz.join("stage").join(wn).join("price-inha.exe"), "fake\n").is_ok()
        && std::fs::create_dir_all(wz.join("la")).is_ok()
        && Cmd::new("zip")
            .cwd(&wz.join("stage"))
            .args(["-qr"])
            .arg(zip.to_string_lossy())
            .arg(wn)
            .run()
            .ok()
        && util::sha256_line(&zip)
            .and_then(|l| util::write(&sha, &l))
            .is_ok();
    if !made {
        t.bad("pwsh: 가짜 윈도 묶음을 만들지 못했다");
        return;
    }
    let zs = zip.to_string_lossy().into_owned();
    let pre = |n: &str| wz.join(n).to_string_lossy().into_owned();
    ps_run(t, &["-From", &zs, "-Prefix", &pre("p1"), "-DryRun"]);
    let pass = t.code == 0 && t.has("[dry-run]") && !wz.join("p1").exists();
    t.check(
        pass,
        "pwsh: install.ps1 -DryRun 은 아무것도 쓰지 않는다",
        "pwsh: install.ps1 -DryRun",
    );
    let _ = util::write(&sha, &format!("{}  {wn}.zip\n", "0".repeat(64)));
    ps_run(
        t,
        &[
            "-From",
            &zs,
            "-Prefix",
            &pre("p2"),
            "-NoSetup",
            "-NoPathUpdate",
        ],
    );
    let pass =
        t.code != 0 && t.has("SHA-256 이 맞지 않는다") && !wz.join("p2/price-inha.exe").exists();
    t.check(
        pass,
        "pwsh: install.ps1 은 sha256 이 틀리면 깔지 않는다",
        "pwsh: install.ps1 sha256 틀림",
    );
    let _ = std::fs::remove_file(&sha);
    ps_run(
        t,
        &[
            "-From",
            &zs,
            "-Prefix",
            &pre("p3"),
            "-NoSetup",
            "-NoPathUpdate",
        ],
    );
    let pass = t.code != 0 && t.has("체크섬 파일이 없다") && !wz.join("p3").exists();
    t.check(
        pass,
        "pwsh: install.ps1 은 sha256 파일이 없으면 깔지 않는다",
        "pwsh: install.ps1 sha256 없음",
    );
    let url = format!("http://example.invalid/{wn}.zip");
    ps_run(
        t,
        &[
            "-From",
            &url,
            "-Prefix",
            &pre("p4"),
            "-NoSetup",
            "-NoPathUpdate",
        ],
    );
    let pass = t.code != 0 && t.has("https 주소만") && !wz.join("p4").exists();
    t.check(
        pass,
        "pwsh: install.ps1 은 http 주소를 거절한다",
        "pwsh: install.ps1 http",
    );
    ps_run(t, &["-Uninstall", "-Prefix", &pre("p5"), "-DryRun"]);
    let pass = t.code == 0 && t.has("깔린 실행 파일이 없다");
    t.check(
        pass,
        "pwsh: install.ps1 -Uninstall 은 예약 작업이 없어도 멈추지 않는다",
        "pwsh: install.ps1 -Uninstall",
    );
}

/// install.ps1을 pwsh로. 맥 · 리눅스는 깨끗한 환경(`env -i`), 윈도는 시스템 환경이 있어야 돌아 물려받는다.
fn ps_run(t: &mut T, args: &[&str]) {
    let wz = t.p("win");
    let w = wz.to_string_lossy().into_owned();
    let mut c = Cmd::new("pwsh");
    if !cfg!(windows) {
        let path = format!(
            "{}:{}",
            t.p("fakebin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        c = c
            .clear_env()
            .env("PATH", &path)
            .env("TMPDIR", &t.t.to_string_lossy());
    }
    let o = c
        .env("HOME", &w)
        .env("LOCALAPPDATA", &wz.join("la").to_string_lossy())
        .env("USERPROFILE", &w)
        .args(["-NoProfile", "-NonInteractive", "-File"])
        .arg(t.root.join("install.ps1").to_string_lossy())
        .args(args.iter().copied())
        .run_merged();
    t.take(&o);
}
