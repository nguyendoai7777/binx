#!/usr/bin/env bash
# Mở binx bản debug để xem tay: build `cargo build` rồi chạy; không đối số = TUI, còn lại chuyển nguyên đối số cho binx.
# Gốc workspace gọi sang đây (`bash start.sh binx …`, `pwsh start.ps1 binx …`); chạy thẳng cũng được, kể cả từ worktree
# (build ở target/w<N>):
#   bash binx/start.sh                    TUI (Commands / Processes / Disk / Network): 1–4 đổi tab, Tab đổi khung, / lọc,
#                                         Shift+? trợ giúp, q thoát
#   bash binx/start.sh list               danh sách lệnh có sẵn; `run <lệnh>` chạy lệnh mà không cần cài (symlink / hardlink)
#   bash binx/start.sh run disk -c .      mọi lệnh con / cờ của binx đều dùng được: status, ipcfg -4, pfind node, disk -a …
#   bash binx/start.sh install            cài BẢN DEBUG vào thư mục dev riêng `<build>/binx-dev`, KHÔNG sửa PATH / ~/.zshrc /
#                                         $PROFILE (tự thêm --dir … --no-path --no-profile) ⇒ không đè bản đã cài. Cài thật
#                                         thì tự truyền --dir, hoặc cài bản release. `uninstall`: cùng luật.
#   bash binx/start.sh help               trợ giúp của binx; `-h` / `--help` = trợ giúp của script này
# Mặc định theo dõi mã (tools/watch-run.mjs của gốc): lưu tệp ⇒ build lại, đóng bản đang chạy, mở bản mới (TUI mất trạng
# thái đang mở). Thêm --no-watch (ở vị trí bất kỳ) hoặc XDESKTOP_NO_WATCH=1 để chỉ build rồi chạy một lần.
#   bash binx/start.sh --plans            binx chưa có plan ⇒ in rỗng (start.sh gốc bỏ bước hỏi plan)
# Master build ở binx/target/start; worktree w<N> build ở binx/target/w<N> (D-18) — không trộn: cargo dễ đưa ra exe của
# nguồn khác.
set -euo pipefail
repo="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$repo"
until [ -f "$root/tools/script-lib.sh" ]; do
  [ "$root" != / ] || { echo "Không thấy gốc workspace xdesktop (tools/script-lib.sh) phía trên $repo" >&2; exit 1; }
  root="$(dirname "$root")"
done
. "$root/tools/script-lib.sh"
repo="$(xd_path "$repo")"

xd_parse_watch "$@"
set -- "${xd_args[@]+"${xd_args[@]}"}"

case "${1:-}" in
  --plans) exit 0 ;;
  -h|--help) sed -n '2,/^set -euo/p' "$0" | grep '^#' | sed 's/^# \{0,1\}//'; exit 0 ;;
esac

# Master build ở binx/target/start; worktree w<N> build ở binx/target/w<N> (D-18).
export CARGO_TARGET_DIR="$root/binx/target/$(xd_target_name "$repo" binx)"
echo "binx từ $repo"

# `install` / `uninstall` chép chính exe vào thư mục đích rồi sửa PATH + shell rc / $PROFILE ⇒ chạy từ target/debug sẽ đè
# bản đang cài và làm bẩn cấu hình shell của máy. Không truyền --dir ⇒ cài vào thư mục dev riêng (không đụng gì bên ngoài);
# truyền --dir (người dùng tự chịu) thì giữ nguyên đối số.
case "${1:-}" in
  install|uninstall)
    has_dir=""
    for a in "$@"; do [ "$a" = --dir ] && has_dir=1; done
    if [ -z "$has_dir" ]; then
      dev="$CARGO_TARGET_DIR/binx-dev"
      echo "binx (debug): cài vào thư mục dev $dev — không sửa PATH / shell rc / \$PROFILE"
      echo "  dùng thử: PATH=$dev:\$PATH   (PowerShell: \$env:PATH = '$dev;' + \$env:PATH)"
      set -- "$@" --dir "$dev" --no-path --no-profile
    fi
    ;;
esac

xd_run_app "$CARGO_TARGET_DIR/debug/binx" "$repo/src|$repo/Cargo.toml" \
  ${1+"$@"} -- --manifest-path "$repo/Cargo.toml"
