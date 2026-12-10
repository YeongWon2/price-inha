//! install.sh 시험 1~14(옛 test-install.sh와 같은 차례 · 같은 글).

use std::path::Path;

use super::{T, empty, make_release};
use crate::core::proc::Cmd;
use crate::core::util;

pub fn all(t: &mut T) -> Result<(), String> {
    let rel = make_release(&t.p("r1"), "v9.9.9", None)?;
    let rel = rel.to_string_lossy().into_owned();
    install(t, &rel);
    refuse(t)?;
    dry_uninstall(t, &rel);
    unsupported(t, &rel);
    no_cargo(t);
    tty(t, &rel);
    t.inst(&t.p("h14"), &["--frm", "x"], &[], None);
    let pass = t.code != 0 && t.has("모르는 선택");
    t.check(pass, "모르는 선택을 거절한다", "모르는 선택");
    Ok(())
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// 1 로컬 묶음으로 깔린다 · 2 다시 깔면 .prev.
fn install(t: &mut T, rel: &str) {
    let (h, p) = (t.p("h1"), t.p("p1"));
    let ps = s(&p);
    t.inst(&h, &["--from", rel, "--prefix", &ps], &[], None);
    let bin = p.join("price-inha");
    let ver = Cmd::new(&s(&bin))
        .arg("--version")
        .run()
        .stdout
        .trim()
        .to_string();
    let pass = t.code == 0
        && bin.is_file()
        && ver == "price-inha 9.9.9"
        && t.has("SHA-256 확인")
        && t.has("price-inha setup");
    if pass {
        t.ok("로컬 묶음 --from 으로 깔린다 (sha256 확인 · setup 안내)");
    } else {
        t.bad(&format!("로컬 묶음 --from 으로 깔린다 (종료 {})", t.code));
        t.show();
    }
    if t.has("PATH 에 없다") && t.has(&format!("export PATH=\"{ps}:")) {
        t.ok("PATH 에 없으면 넣는 법만 안내한다");
    } else {
        t.bad("PATH 에 없으면 넣는 법만 안내한다");
        t.show();
    }
    if empty(&h) {
        t.ok("홈에 아무것도 쓰지 않는다 (셸 설정 파일 · 보관 폴더)");
    } else {
        let names: Vec<String> = std::fs::read_dir(&h)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        t.bad(&format!("홈에 무언가 썼다: {}", names.join(" ")));
    }
    t.inst(
        &h,
        &["--from", rel, "--prefix", &ps, "--no-setup"],
        &[],
        None,
    );
    let pass = t.code == 0 && p.join("price-inha.prev").is_file();
    t.check(
        pass,
        "다시 깔면 앞 실행 파일을 price-inha.prev 로 남긴다",
        "다시 깔기",
    );
}

/// 3~6 깔지 않아야 하는 묶음.
fn refuse(t: &mut T) -> Result<(), String> {
    // 3 sha256이 틀리면
    let r2 = make_release(&t.p("r2"), "v9.9.9", None)?;
    let n2 = r2
        .file_name()
        .map_or_default(|x| x.to_string_lossy().into_owned());
    util::write(
        &t.p("r2").join(format!("{n2}.sha256")),
        &format!("{}  {n2}\n", "0".repeat(64)),
    )?;
    refused(
        t,
        "3",
        &r2,
        "SHA-256 이 맞지 않는다",
        "sha256 이 틀리면 깔지 않는다",
        "sha256 이 틀리면 깔지 않는다",
    );
    // 4 sha256 파일이 없으면
    let r4 = make_release(&t.p("r4"), "v9.9.9", None)?;
    let _ = std::fs::remove_file(t.p("r4").join(format!("{n2}.sha256")));
    refused(
        t,
        "4",
        &r4,
        "체크섬 파일이 없다",
        "sha256 파일이 없으면 깔지 않는다",
        "sha256 파일이 없으면 깔지 않는다",
    );
    // 5 다른 묶음의 sha256이면
    let r5 = make_release(&t.p("r5"), "v9.9.9", None)?;
    let sf = t.p("r5").join(format!("{n2}.sha256"));
    let text = util::read(&sf)?.replacen("price-inha-v9.9.9", "price-inha-v1.0.0", 1);
    util::write(&sf, &text)?;
    refused(
        t,
        "5",
        &r5,
        "다른 묶음",
        "다른 묶음 이름의 sha256 이면 깔지 않는다",
        "다른 묶음 이름의 sha256",
    );
    // 6 이 컴퓨터에서 돌지 않는 실행 파일은 놓지 않는다
    let r6 = make_release(&t.p("r6"), "v9.9.9", Some("#!/bin/sh\nexit 1"))?;
    refused(
        t,
        "6",
        &r6,
        "돌지 않는다",
        "돌지 않는 실행 파일은 놓지 않는다",
        "돌지 않는 실행 파일",
    );
    Ok(())
}

fn refused(t: &mut T, n: &str, rel: &Path, msg: &str, good: &str, bad: &str) {
    let p = t.p(&format!("p{n}"));
    t.inst(
        &t.p(&format!("h{n}")),
        &["--from", &s(rel), "--prefix", &s(&p), "--no-setup"],
        &[],
        None,
    );
    let pass = t.code != 0 && !p.join("price-inha").exists() && t.has(msg);
    t.check(pass, good, bad);
}

/// 7 --dry-run · 8 --uninstall · 9 자동 실행 등록이 남은 지우기.
fn dry_uninstall(t: &mut T, rel: &str) {
    let (h7, p7) = (t.p("h7"), t.p("p7"));
    t.inst(
        &h7,
        &["--from", rel, "--prefix", &s(&p7), "--dry-run"],
        &[],
        None,
    );
    let leftover = std::fs::read_dir(&t.t)
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("price-inha-install")
        });
    let pass = t.code == 0 && !p7.exists() && empty(&h7) && t.has("[dry-run]") && !leftover;
    t.check(
        pass,
        "--dry-run 은 무엇을 할지만 보이고 아무것도 쓰지 않는다",
        "--dry-run",
    );
    let (h, p) = (t.p("h1"), t.p("p1"));
    let _ = util::write(&h.join(".price-inha/keep"), "자료\n");
    t.inst(&h, &["--uninstall", "--prefix", &s(&p)], &[], None);
    let pass = t.code == 0
        && !p.join("price-inha").exists()
        && !p.join("price-inha.prev").exists()
        && h.join(".price-inha/keep").is_file()
        && t.has(&s(&h.join(".price-inha")));
    t.check(
        pass,
        "--uninstall 은 실행 파일만 지우고 보관 폴더 위치를 알린다",
        "--uninstall",
    );
    let (h9, p9) = (t.p("h9"), t.p("p9"));
    t.inst(
        &h9,
        &["--from", rel, "--prefix", &s(&p9), "--no-setup"],
        &[],
        None,
    );
    let _ = util::write(&h9.join(".config/systemd/user/price-inha.service"), "");
    t.inst(&h9, &["--uninstall", "--prefix", &s(&p9)], &[], None);
    let pass = t.code != 0 && p9.join("price-inha").exists() && t.has("service uninstall");
    t.check(
        pass,
        "자동 실행 등록이 있으면 지우기 전에 service uninstall 을 알린다",
        "등록이 남은 지우기",
    );
}

/// 10 지원하지 않는 운영체제 · CPU · 윈도 · 11 http 주소 거절.
fn unsupported(t: &mut T, rel: &str) {
    let (h, p) = (t.p("h10"), t.p("p10"));
    let args = ["--from", rel, "--prefix", &s(&p), "--no-setup"];
    t.inst(&h, &args, &[("PRICE_INHA_OS", "FreeBSD")], None);
    let pass = t.code != 0 && !p.exists() && t.has("지원하지 않는 운영체제: FreeBSD");
    t.check(
        pass,
        "지원하지 않는 운영체제는 까닭을 말하고 끝난다",
        "지원하지 않는 운영체제",
    );
    t.inst(&h, &args, &[("PRICE_INHA_ARCH", "riscv64")], None);
    let pass = t.code != 0 && !p.exists() && t.has("지원하지 않는 CPU: riscv64");
    t.check(
        pass,
        "지원하지 않는 CPU 는 까닭을 말하고 끝난다",
        "지원하지 않는 CPU",
    );
    t.inst(&h, &args, &[("PRICE_INHA_OS", "MINGW64_NT-10.0")], None);
    let pass = t.code != 0 && t.has("install.ps1");
    t.check(
        pass,
        "윈도에서는 install.ps1 을 쓰라고 말하고 끝난다",
        "윈도",
    );
    let (h, p) = (t.p("h11"), t.p("p11"));
    let url = "http://example.invalid/price-inha-v9.9.9-linux-x86_64.tar.gz";
    t.inst(
        &h,
        &["--from", url, "--prefix", &s(&p), "--no-setup"],
        &[],
        None,
    );
    let pass = t.code != 0 && t.has("https 주소만") && !p.exists();
    t.check(pass, "--from 의 http 주소를 거절한다", "--from http");
    t.inst(
        &h,
        &["--prefix", &s(&p), "--no-setup"],
        &[("PRICE_INHA_RELEASE_URL", "http://example.invalid/rel")],
        None,
    );
    let pass = t.code != 0 && t.has("https 주소만") && !p.exists();
    t.check(
        pass,
        "PRICE_INHA_RELEASE_URL 의 http 주소를 거절한다",
        "PRICE_INHA_RELEASE_URL http",
    );
}

/// 12 cargo가 없으면 소스로 짓지 않고 Rust 설치 안내만 한다.
fn no_cargo(t: &mut T) {
    let path = format!("{}:/usr/bin:/bin", t.p("fakebin").display());
    if Cmd::new("sh")
        .clear_env()
        .env("PATH", &path)
        .args(["-c", "command -v cargo"])
        .run()
        .ok()
    {
        println!("- 참고: /usr/bin · /bin 에 cargo 가 있어 'cargo 없음' 시험은 건너뛴다");
        return;
    }
    let p = t.p("p12");
    t.inst(
        &t.p("h12"),
        &["--from-source", "--prefix", &s(&p), "--no-setup"],
        &[],
        None,
    );
    let pass = t.code != 0 && t.has("rustup.rs") && !p.exists();
    t.check(
        pass,
        "cargo 가 없으면 Rust 설치 안내만 하고 끝난다",
        "cargo 없음",
    );
}

/// 13 터미널이 있으면 setup을 묻고, 예(기본)면 실행한다 · 아니오면 안내만.
fn tty(t: &mut T, rel: &str) {
    let (h, p) = (t.p("h13"), t.p("p13"));
    let args = ["--from", rel, "--prefix", &s(&p)];
    let yes = t.p("tty-yes");
    let _ = util::write(&yes, "\n");
    t.inst(&h, &args, &[], Some(&yes));
    let y = util::read(&yes).unwrap_or_default();
    if t.code == 0 && y.contains("지금 실행할까요") && y.contains("가짜 setup") {
        t.ok("터미널에서 묻고 기본(예)이면 price-inha setup 을 실행한다");
    } else {
        t.bad(&format!("setup 묻기 · 예 (종료 {})", t.code));
        t.show();
        for l in y.lines() {
            println!("    tty: {l}");
        }
    }
    let no = t.p("tty-no");
    let _ = util::write(&no, "n\n");
    t.inst(&h, &args, &[], Some(&no));
    let n = util::read(&no).unwrap_or_default();
    let pass = t.code == 0 && !n.contains("가짜 setup") && t.has("price-inha setup`을 실행하세요");
    t.check(
        pass,
        "아니오면 실행하지 않고 안내만 한다",
        "setup 묻기 · 아니오",
    );
}
