//! 설치 시험 8~14: 지우기 · 지원하지 않는 곳 · http · cargo 없음 · setup 묻기 · 모르는 선택.

use super::T;
use crate::common::say;

/// 8~14: 지우기 · 지원하지 않는 곳 · http · cargo 없음 · setup 묻기 · 모르는 선택.
pub(super) fn sh_more_cases(x: &mut T, t: &str, rel: &str, h: &str, p: &str) {
    let keep = x.native(&format!("{h}/.price-inha"));
    let _ = std::fs::create_dir_all(&keep);
    let _ = std::fs::write(keep.join("keep"), "자료\n");
    x.inst_run("", "", &[h, "--uninstall", "--prefix", p]);
    let c = x.code == 0
        && !x.exists(&format!("{p}/price-inha"))
        && !x.exists(&format!("{p}/price-inha.prev"))
        && keep.join("keep").is_file()
        && x.has(&format!("{h}/.price-inha"));
    x.judge(
        c,
        "--uninstall 은 실행 파일만 지우고 보관 폴더 위치를 알린다",
        "--uninstall",
    );

    let (h9, p9) = (format!("{t}/h9"), format!("{t}/p9"));
    x.inst_run("", "", &[&h9, "--from", rel, "--prefix", &p9, "--no-setup"]);
    let unit = x.native(&format!("{h9}/.config/systemd/user"));
    let _ = std::fs::create_dir_all(&unit);
    let _ = std::fs::write(unit.join("price-inha.service"), "");
    x.inst_run("", "", &[&h9, "--uninstall", "--prefix", &p9]);
    let c = x.code != 0 && x.exists(&format!("{p9}/price-inha")) && x.has("service uninstall");
    x.judge(
        c,
        "자동 실행 등록이 있으면 지우기 전에 service uninstall 을 알린다",
        "등록이 남은 지우기",
    );

    sh_other_os(x, t, rel);
}

/// 10~12: 지원하지 않는 곳 · http · cargo 없음 (그리고 13~14).
fn sh_other_os(x: &mut T, t: &str, rel: &str) {
    let (h10, p10) = (format!("{t}/h10"), format!("{t}/p10"));
    let a10 = [h10.as_str(), "--from", rel, "--prefix", &p10, "--no-setup"];
    x.inst_run("PRICE_INHA_OS=FreeBSD", "", &a10);
    let c = x.code != 0 && !x.exists(&p10) && x.has("지원하지 않는 운영체제: FreeBSD");
    x.judge(
        c,
        "지원하지 않는 운영체제는 까닭을 말하고 끝난다",
        "지원하지 않는 운영체제",
    );
    x.inst_run("PRICE_INHA_ARCH=riscv64", "", &a10);
    let c = x.code != 0 && !x.exists(&p10) && x.has("지원하지 않는 CPU: riscv64");
    x.judge(
        c,
        "지원하지 않는 CPU 는 까닭을 말하고 끝난다",
        "지원하지 않는 CPU",
    );
    x.inst_run("PRICE_INHA_OS=MINGW64_NT-10.0", "", &a10);
    let c = x.code != 0 && x.has("install.ps1");
    x.judge(c, "윈도에서는 install.ps1 을 쓰라고 말하고 끝난다", "윈도");

    let (h11, p11) = (format!("{t}/h11"), format!("{t}/p11"));
    let url = "http://example.invalid/price-inha-v9.9.9-linux-x86_64.tar.gz";
    x.inst_run(
        "",
        "",
        &[&h11, "--from", url, "--prefix", &p11, "--no-setup"],
    );
    let c = x.code != 0 && x.has("https 주소만") && !x.exists(&p11);
    x.judge(c, "--from 의 http 주소를 거절한다", "--from http");
    x.inst_run(
        "PRICE_INHA_RELEASE_URL=http://example.invalid/rel",
        "",
        &[&h11, "--prefix", &p11, "--no-setup"],
    );
    let c = x.code != 0 && x.has("https 주소만") && !x.exists(&p11);
    x.judge(
        c,
        "PRICE_INHA_RELEASE_URL 의 http 주소를 거절한다",
        "PRICE_INHA_RELEASE_URL http",
    );

    let has_cargo =
        x.sh(
            r#"env -i PATH="$t/fakebin:/usr/bin:/bin" sh -c 'command -v cargo' >/dev/null 2>&1"#,
            &[],
            &[],
        )
        .0 == 0;
    if has_cargo {
        say("- 참고: /usr/bin · /bin 에 cargo 가 있어 'cargo 없음' 시험은 건너뛴다");
    } else {
        let p12 = format!("{t}/p12");
        x.inst_run(
            "",
            "",
            &[
                &format!("{t}/h12"),
                "--from-source",
                "--prefix",
                &p12,
                "--no-setup",
            ],
        );
        let c = x.code != 0 && x.has("rustup.rs") && !x.exists(&p12);
        x.judge(
            c,
            "cargo 가 없으면 Rust 설치 안내만 하고 끝난다",
            "cargo 없음",
        );
    }
    setup_cases(x, t, rel);
}

/// 13~14: 터미널에서 setup 묻기 · 모르는 선택.
fn setup_cases(x: &mut T, t: &str, rel: &str) {
    let (h13, p13) = (format!("{t}/h13"), format!("{t}/p13"));
    let yes = format!("{t}/tty-yes");
    let _ = std::fs::write(x.native(&yes), "\n");
    x.inst_run("", &yes, &[&h13, "--from", rel, "--prefix", &p13]);
    let tty = std::fs::read_to_string(x.native(&yes)).unwrap_or_default();
    if x.code == 0 && tty.contains("지금 실행할까요") && tty.contains("가짜 setup") {
        x.ok("터미널에서 묻고 기본(예)이면 price-inha setup 을 실행한다");
    } else {
        let m = format!("setup 묻기 · 예 (종료 {})", x.code);
        x.bad(&m);
        x.show();
        for l in tty.lines() {
            say(&format!("    tty: {l}"));
        }
    }
    let no = format!("{t}/tty-no");
    let _ = std::fs::write(x.native(&no), "n\n");
    x.inst_run("", &no, &[&h13, "--from", rel, "--prefix", &p13]);
    let tty = std::fs::read_to_string(x.native(&no)).unwrap_or_default();
    let c = x.code == 0 && !tty.contains("가짜 setup") && x.has("price-inha setup`을 실행하세요");
    x.judge(
        c,
        "아니오면 실행하지 않고 안내만 한다",
        "setup 묻기 · 아니오",
    );

    x.inst_run("", "", &[&format!("{t}/h14"), "--frm", "x"]);
    let c = x.code != 0 && x.has("모르는 선택");
    x.judge(c, "모르는 선택을 거절한다", "모르는 선택");
}
