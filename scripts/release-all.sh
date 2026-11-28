#!/usr/bin/env bash
# 릴리스 한 번에(2026-11-28 사용자 "릴리즈도 cli로 자동화해"). GitHub CI 는 쓰지 않는다(결정 10 · 27) — 이 맥에서 돈다.
#   scripts/release-all.sh <판>            예: scripts/release-all.sh 0.1.2
#   scripts/release-all.sh <판> --dry-run  무엇을 할지만 보인다(쓰기 · 빌드 · push · 올리기 없음)
# 하는 일(차례대로, 하나라도 실패하면 멈춘다 — 태그 · 올리기 전에 멈추면 바깥에 남는 것이 없다):
#   1. 확인: main · 작업 폴더 깨끗 · origin/main 과 같음 · 새 판 > 직전 정식 태그 · 그 태그가 아직 없음 · 도구(gh 로그인 ·
#      rustup 대상 다섯 · mingw-w64 · zig · zip)
#   2. 판 올리기: 루트 Cargo.toml [workspace.package] version · Cargo.lock → 커밋 → push(push 전 검사)
#   3. 릴리스 앞 검사 한 번: 직전 정식 태그 뒤 영향 범위, 캐시 없이(release.sh 와 같은 규칙)
#   4. 다섯 대상 빌드(scripts/release.sh --verified): macOS arm64 · x86_64, 윈도 x86_64(mingw-w64), Linux x86_64 · arm64
#      (zig — glibc 2.17). 맥 두 대상은 실행해 판을 확인(x86_64 는 Rosetta), 묶음마다 SHA-256 확인
#   5. 태그 v<판> → push → gh release create(묶음 · .sha256 · LATEST · install.sh · install.ps1, 설명은 직전 태그 뒤 커밋 제목)
#   6. 공개 주소(releases/latest/download)로 LATEST 와 묶음을 받아 SHA-256 확인 → dist/ · 임시 폴더 지우기
set -euo pipefail
cd "$(dirname "$0")/.."

ver=""; dry=0
for a in "$@"; do
  case "$a" in
    --dry-run) dry=1 ;;
    -h | --help) sed -n '2,13p' "$0"; exit 0 ;;
    -*) echo "모르는 선택: $a (--dry-run · --help)" >&2; exit 2 ;;
    *) ver=$a ;;
  esac
done
die() { echo "release-all: $*" >&2; exit 1; }
say() { printf '\n── %s\n' "$*"; }
run() { if [ "$dry" -eq 1 ]; then echo "[dry-run] $*"; else "$@"; fi; }
[[ "$ver" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "판은 숫자.숫자.숫자 (예: 0.1.2)"
tag="v$ver"
repo=YeongWon2/price-inha
targets=(x86_64-apple-darwin x86_64-pc-windows-gnu x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu)

# ── 1. 확인
say "1. 확인"
if [ "$dry" -eq 1 ]; then
  [ "$(git rev-parse --abbrev-ref HEAD)" = main ] || echo "- 참고: main 이 아니다(실제로는 멈춘다)"
  [ -z "$(git status --porcelain)" ] || echo "- 참고: 커밋하지 않은 변경이 있다(실제로는 멈춘다)"
else
  [ "$(git rev-parse --abbrev-ref HEAD)" = main ] || die "main 에서 돌린다"
  [ -z "$(git status --porcelain)" ] || die "작업 폴더가 깨끗해야 한다(커밋하지 않은 변경이 있다)"
fi
run git fetch -q origin main
[ "$dry" -eq 1 ] || [ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] || die "origin/main 과 같아야 한다(먼저 push · pull)"
prev=$(git tag --list 'v*' --sort=-v:refname | grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' | head -1 || true)
if [ -n "$prev" ]; then
  newest=$(printf '%s\n%s\n' "$prev" "$tag" | sort -V | tail -1)
  [ "$newest" = "$tag" ] && [ "$prev" != "$tag" ] || die "새 판 $tag 이 직전 정식 태그 $prev 보다 커야 한다"
fi
git rev-parse -q --verify "refs/tags/$tag" >/dev/null && die "태그 $tag 가 이미 있다"
rustup_bin=/opt/homebrew/opt/rustup/bin
toolchain=$(rustc --version | awk '{print $2}')
need=()
command -v gh >/dev/null || need+=("gh — brew install gh")
command -v zip >/dev/null || need+=("zip")
command -v x86_64-w64-mingw32-gcc >/dev/null || need+=("mingw-w64 — brew install mingw-w64")
command -v zig >/dev/null || need+=("zig — brew install zig")
[ -x "$rustup_bin/rustup" ] || need+=("rustup — brew install rustup")
if [ -x "$rustup_bin/rustup" ]; then
  have=$("$rustup_bin/rustup" target list --installed --toolchain "$toolchain" 2>/dev/null || true)
  for t in "${targets[@]}"; do grep -qx "$t" <<<"$have" || need+=("Rust 대상 $t — rustup target add --toolchain $toolchain $t"); done
fi
if [ "${#need[@]}" -gt 0 ]; then
  printf '없는 것:\n'; printf '  - %s\n' "${need[@]}"
  [ "$dry" -eq 1 ] || die "위의 것을 깐 뒤 다시 돌린다"
fi
[ "$dry" -eq 1 ] || gh auth status >/dev/null 2>&1 || die "gh 로그인이 필요하다(gh auth login)"
echo "판: $tag · 직전: ${prev:-없음} · 대상: macos-arm64 ${targets[*]}"

# ── 2. 판 올리기
say "2. 판 올리기 ($tag)"
cur=$(awk -F'"' '/^\[workspace\.package\]/ { p = 1; next } /^\[/ { p = 0 } p && /^version *=/ { print $2; exit }' Cargo.toml)
if [ "$cur" != "$ver" ]; then
  if [ "$dry" -eq 1 ]; then echo "[dry-run] Cargo.toml version $cur → $ver · Cargo.lock · 커밋 · push"
  else
    awk -v v="$ver" '/^\[workspace\.package\]/ { p = 1 } /^\[/ && !/^\[workspace\.package\]/ { p = 0 }
      p && /^version *=/ && !d { print "version = \"" v "\""; d = 1; next } { print }' Cargo.toml >Cargo.toml.new
    mv Cargo.toml.new Cargo.toml
    cargo update -w -q
    git add Cargo.toml Cargo.lock
    git commit -q -m "chore: 판 $ver"
    # 루트 Cargo.toml 이 바뀌면 검사 규칙 지문이 바뀌어 자체 시험을 다시 돌려야 push 전 검사가 통과한다(pipeline.md 9장).
    nice -n 10 python3.14 scripts/selftest.py >/dev/null || die "검사기 자체 시험이 통과하지 않는다"
    git push -q origin main
  fi
else echo "이미 $ver"; fi

# ── 3. 릴리스 앞 검사(한 번)
say "3. 릴리스 앞 검사"
if [ -n "$prev" ]; then run bash scripts/verify.sh --affected --base "$prev" --no-cache
else run bash scripts/verify.sh --full --no-cache; fi

# ── 4. 다섯 대상 빌드
say "4. 다섯 대상 빌드"
zigdir=$(mktemp -d "${TMPDIR:-/tmp}/price-inha-zigcc.XXXXXX")
trap 'rm -rf "$zigdir"' EXIT
for arch in x86_64 aarch64; do
  # zig cc 감싸개: rustc 의 --target 인자와 zig 가 모르는 aarch64 링커 인자를 거른다(glibc 2.17).
  cat >"$zigdir/$arch-cc" <<EOF
#!/bin/sh
args=""
for a in "\$@"; do case "\$a" in --target=*|-target|-Wl,--fix-cortex-a53-843419|--fix-cortex-a53-843419) ;; *) args="\$args \\"\$a\\"";; esac; done
eval exec zig cc -target $arch-linux-gnu.2.17 \$args
EOF
  chmod +x "$zigdir/$arch-cc"
done
run find dist -delete 2>/dev/null || true
run bash scripts/release.sh --verified
for t in "${targets[@]}"; do
  case "$t" in
    x86_64-pc-windows-gnu) env_set=(CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc) ;;
    x86_64-unknown-linux-gnu) env_set=("CC_x86_64_unknown_linux_gnu=$zigdir/x86_64-cc" "AR_x86_64_unknown_linux_gnu=zig ar" "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=$zigdir/x86_64-cc") ;;
    aarch64-unknown-linux-gnu) env_set=("CC_aarch64_unknown_linux_gnu=$zigdir/aarch64-cc" "AR_aarch64_unknown_linux_gnu=zig ar" "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=$zigdir/aarch64-cc") ;;
    *) env_set=() ;;
  esac
  run env PATH="$rustup_bin:$PATH" RUSTUP_TOOLCHAIN="$toolchain" ${env_set[@]+"${env_set[@]}"} bash scripts/release.sh --verified --target "$t"
done
if [ "$dry" -eq 0 ]; then
  tdir=${CARGO_TARGET_DIR:-target}
  got=$("$tdir/release/price-inha" --version); [ "$got" = "price-inha $ver" ] || die "macOS arm64 판이 다르다: $got"
  if arch -x86_64 /usr/bin/true 2>/dev/null; then
    got=$(arch -x86_64 "$tdir/x86_64-apple-darwin/release/price-inha" --version)
    [ "$got" = "price-inha $ver" ] || die "macOS x86_64 판이 다르다: $got"
  else echo "- 참고: Rosetta 가 없어 macOS x86_64 실행 확인은 건너뛴다"; fi
  (cd dist && shasum -a 256 -c ./*.sha256) || die "묶음 SHA-256 이 맞지 않다"
  n=$(ls dist/price-inha-"$tag"-* 2>/dev/null | grep -vc '\.sha256$' || true)
  [ "$n" -eq 5 ] || die "묶음이 다섯 개가 아니다($n)"
fi

# ── 5. 태그 · 올리기
say "5. 태그 · 올리기"
notes=$(mktemp "${TMPDIR:-/tmp}/price-inha-notes.XXXXXX")
{
  echo "## 설치"
  echo
  echo "- macOS · Linux: \`curl --proto '=https' --tlsv1.2 -fsSL https://raw.githubusercontent.com/$repo/main/install.sh | sh\`"
  echo "- 윈도(PowerShell): \`irm https://raw.githubusercontent.com/$repo/main/install.ps1 | iex\` (SmartScreen 창이 뜨면 \"추가 정보 → 실행\")"
  echo "- 키 없이 30초 체험: \`price-inha demo\`"
  echo
  echo "## ${prev:-처음} 뒤로 바뀐 것"
  echo
  git log --no-merges --format='- %s' "${prev:+$prev..}HEAD" | grep -vE '^- (docs|test|style|chore)(\(|:)' | head -40 || true
  echo
  echo "묶음: macOS arm64 · x86_64, 윈도 x86_64, Linux x86_64 · arm64(glibc 2.17 이상). 묶음마다 \`.sha256\`이 있고 설치 스크립트가 확인한 뒤에만 깝니다. 모의계좌(\`pi-paper\`) 전용 — 실제 증권사로 주문을 보내지 않습니다."
} >"$notes"
if [ "$dry" -eq 1 ]; then echo "[dry-run] 릴리스 설명:"; sed 's/^/    /' "$notes"; fi
run git tag "$tag"
run git push -q origin "$tag"
run gh release create "$tag" -R "$repo" dist/price-inha-"$tag"-* dist/LATEST install.sh install.ps1 \
  --title "$tag" --notes-file "$notes"
rm -f "$notes"

# ── 6. 받아서 확인 · 정리
say "6. 공개 주소로 받아 확인"
if [ "$dry" -eq 0 ]; then
  dl=$(mktemp -d "${TMPDIR:-/tmp}/price-inha-dl.XXXXXX")
  base="https://github.com/$repo/releases/latest/download"
  latest=$(curl -fsSL "$base/LATEST")
  [ "$latest" = "$tag" ] || die "공개 LATEST 가 $latest 다($tag 이어야 한다)"
  for f in dist/price-inha-"$tag"-*; do
    case "$f" in *.sha256) continue ;; esac
    name=$(basename "$f")
    curl -fsSL -o "$dl/$name" "$base/$name"
    curl -fsSL -o "$dl/$name.sha256" "$base/$name.sha256"
  done
  (cd "$dl" && shasum -a 256 -c ./*.sha256) || die "받은 묶음의 SHA-256 이 맞지 않다"
  rm -rf "$dl" dist
  echo "끝: https://github.com/$repo/releases/tag/$tag"
else
  echo "[dry-run] LATEST 와 묶음 다섯을 받아 SHA-256 확인 → dist/ 지우기"
fi
