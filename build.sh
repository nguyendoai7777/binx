#!/usr/bin/env bash
# Build bản release của binx — một exe duy nhất (multi-call CLI + TUI), ra
# <gốc>/release/binx/binx_<version>_<os>_<arch>[.exe] + .sha256. Gốc workspace gọi sang đây
# (`bash build.sh --project binx`); chạy thẳng cũng được, kể cả từ worktree (build ở binx/target/w<N>):
#   bash binx/build.sh [-f | --force]    # --force: biên dịch lại mã của ta, giữ thư viện đã build
#   bash binx/build.sh --plans           # binx chưa có plan ⇒ in rỗng
# Chỉ build cho máy đang chạy: không nhận --os / --arch / --chip (Windows x64, macOS x64 / arm64, Linux x64).
# Windows (Git Bash) ⇒ build.ps1.
set -euo pipefail
repo="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$repo"
until [ -f "$root/tools/script-lib.sh" ]; do
  [ "$root" != / ] || { echo "Không thấy gốc workspace xdesktop (tools/script-lib.sh) phía trên $repo" >&2; exit 1; }
  root="$(dirname "$root")"
done
. "$root/tools/script-lib.sh"
repo="$(xd_path "$repo")"

force=""
while [ $# -gt 0 ]; do
  case "$1" in
    --plans) exit 0 ;;
    -f|--force) force=1; shift ;;
    --os|--arch|--chip) echo "binx chỉ build cho máy đang chạy, không nhận $1." >&2; exit 1 ;;
    *) echo "Không hiểu tham số: $1" >&2; exit 1 ;;
  esac
done

case "$(uname -s)" in
  MINGW*|MSYS*|CYGWIN*) exec pwsh -NoProfile -File "$(cygpath -w "$repo/build.ps1")" ${force:+-Force} ;;
  Darwin) host_os=macos ;;
  *) host_os=linux ;;
esac

# Master build ở binx/target; worktree w<N> ở binx/target/w<N> (D-18) — không trộn nguồn trong một thư mục build.
if [ -z "${CARGO_TARGET_DIR:-}" ]; then
  name="$(xd_target_name "$repo" binx)"
  if [ "$name" = start ]; then export CARGO_TARGET_DIR="$root/binx/target"; else export CARGO_TARGET_DIR="$root/binx/target/$name"; fi
fi

case "$(uname -m)" in
  x86_64|amd64) arch=x64 ;;
  arm64|aarch64) arch=arm64 ;;
  *) echo "Kiến trúc $(uname -m) chưa hỗ trợ (x64 / arm64)." >&2; exit 1 ;;
esac
if [ "$host_os" = linux ]; then
  [ "$arch" = x64 ] || { echo "Linux chỉ build x64 (bản amd64)." >&2; exit 1; }
  arch=amd64
fi

manifest="$repo/Cargo.toml"
version="$(tr -d '\r' < "$manifest" | sed -n 's/^version = "\(.*\)"$/\1/p' | head -1)"
[ -n "$version" ] || { echo "Không đọc được version trong $manifest" >&2; exit 1; }
[ -z "$force" ] || cargo clean --release --manifest-path "$manifest" -p binx
node "$prune" build --release --locked --manifest-path "$manifest"
bin="$CARGO_TARGET_DIR/release/binx$ext"
[ -f "$bin" ] || { echo "Thiếu $bin sau khi build." >&2; exit 1; }

out="$root/release/binx"
file="binx_${version}_${host_os}_${arch}$ext"
mkdir -p "$out"
cp "$bin" "$out/$file"
if command -v sha256sum >/dev/null 2>&1; then
  (cd "$out" && sha256sum "$file" > "$file.sha256")
else
  (cd "$out" && shasum -a 256 "$file" > "$file.sha256")
fi
cat "$out/$file.sha256"
printf '\nXong: %s\n' "$out/$file"
