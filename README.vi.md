# binx

[English](./README.md) | [Tiếng Việt](./README.vi.md)

**binx** là một tệp nhị phân Rust duy nhất (multi-call binary, 0 dependency ngoài, dung lượng ~650 KB) thay thế toàn bộ alias / hàm shell và mang bộ lệnh Unix lên Windows — giúp thời gian khởi động terminal gần như bằng 0 trên **Linux, macOS và Windows** (`zsh`, `bash`, `fish`, `pwsh`, `pwsh7`, `cmd`).

---

## Công dụng & Ưu điểm

- **Mở terminal siêu nhanh (~0 ms)**: Thay vì nhét hàng chục hàm vào `~/.zshrc`, `~/.bashrc` hay `$PROFILE`, mỗi lệnh là một điểm vào thực thi trong `$PATH` (`symlink` trên Linux/macOS, `hardlink` không tốn thêm dung lượng trên Windows).
- **1 file duy nhất, 0 dependency ngoài**: Viết thuần Rust `std` (~650 KB bản release). Không runtime, không tiến trình nền tốn RAM, không sinh file completion rời.
- **Đồng nhất cả 3 hệ điều hành**: `ii .` và `open .` đều mở Explorer / Finder / trình quản lý tệp; `disk`, `pfind`, `pkill`, `ipcfg` và bộ lệnh tắt dev (`gst`, `bi`, `ba`, `pi`, `nr`…) chạy y hệt trên Windows, macOS, Linux.
- **Bộ lệnh Unix native cho Windows**: Có sẵn `rm -rf`, `cat`, `grep`, `pwd`, `ls`, `ll`, `mkdir -p`, `cp`, `mv`, `touch`, `head`, `tail`, `wc`, `which`, `nano`, `sudo`, `clear` chạy trực tiếp trên `pwsh`, `pwsh7`, `cmd` — đồng thời không đè coreutils hệ thống trên Linux/macOS.
- **Gợi ý cờ & đường dẫn đóng gói trong binary**: `binx __complete` tự gợi ý cờ kèm mô tả và đường dẫn ngay trong Rust, hoạt động cả trên terminal thuần lẫn popup **VS Code Terminal IntelliSense**.

---

## Yêu cầu trước khi build

- Đã cài [Rust toolchain](https://rustup.rs/) (stable, edition 2024)
- Trên Windows: MSVC Build Tools (môi trường Rust chuẩn trên Windows)

---

## Cách Build

```bash
cd binx
cargo build --release
```

Tệp nhị phân sau khi build:
- **Linux / macOS**: `./target/release/binx`
- **Windows**: `.\target\release\binx.exe`

---

## Cách Cài đặt & Gỡ cài đặt

### Cài đặt nhanh (1 lệnh duy nhất)

**Linux / macOS:**
```bash
./target/release/binx install
```

**Windows (PowerShell 7 / Windows PowerShell / cmd):**
```powershell
.\target\release\binx.exe install
```

### `binx install` tự động làm những gì?

1. Chép chính `binx` vào thư mục bin mặc định:
   - Linux / macOS: `~/.local/bin`
   - Windows: `%USERPROFILE%\bin`
2. Tạo điểm vào cho toàn bộ lệnh phù hợp với hệ điều hành:
   - **Linux**: symlink tương đối `<cmd> -> binx` cho **31 lệnh** (giữ nguyên coreutils & `clear` gốc của hệ thống).
   - **macOS**: symlink tương đối `<cmd> -> binx` cho **30 lệnh** (giữ nguyên `/usr/bin/open`, coreutils & `clear` gốc của hệ thống).
   - **Windows**: hardlink NTFS `<cmd>.exe` cho **46 lệnh** (29 lệnh chung + 17 lệnh Unix; giữ nguyên built-in `ii` và `cls`; không cần quyền Admin, 0 byte dung lượng thêm).
3. Tự nối `PATH` và gắn đúng 1 dòng hook gợi ý trong khối `# >>> binx >>>`:
   - Linux / macOS: cập nhật `~/.zshrc`, `~/.bashrc`, hoặc `~/.config/fish/config.fish`.
   - Windows: cập nhật User `Path` trong `HKCU\Environment` (không bị cắt 1024 ký tự như `setx`) và gỡ các built-in alias/function xung đột của PowerShell (`rm`, `cat`, `pwd`, `ls`, `cp`, `mv`, `mkdir`) cho cả PowerShell 7 và Windows PowerShell 5.1.

Mở terminal mới (hoặc chạy `source ~/.zshrc`) sau khi cài là dùng được ngay.

### Các cờ khi cài / gỡ

```bash
binx install [--dir <path>] [--no-path] [--no-profile] [--force]
binx uninstall [--dir <path>] [--no-path] [--no-profile]
```

| Cờ | Tác dụng |
|---|---|
| `--dir <path>` | Cài vào / gỡ từ thư mục tự chọn |
| `--no-path` | Không tự sửa `PATH` / tệp rc của shell |
| `--no-profile` | (Windows) Không sửa PowerShell `$PROFILE` |
| `--force`, `-f` | Ghi đè các tệp cũ không do `binx` quản lý |

---

## Hướng dẫn sử dụng

### Giao diện TUI & Lệnh quản lý

```bash
binx                            # Mở giao diện TUI kiểu lazygit (Commands, Processes, Disk, Network)
binx status [--dir <path>]      # Kiểm tra thư mục cài, PATH, link & các hàm trùng trong ~/.zshrc
binx list                       # Liệt kê toàn bộ lệnh tích hợp
binx run <cmd> [args...]        # Chạy thử trực tiếp bất kỳ lệnh nào mà không cần link
binx hook <zsh|bash|fish|pwsh>  # In đoạn hook mỏng gọi `binx __complete`
binx --version                  # Xem phiên bản
```

Trong giao diện `binx`: `1`–`4` chuyển tab, `Tab` đổi pane, `Enter` chạy lệnh (tự mở dialog nhập tham số kèm gợi ý nếu cần), `a` luôn mở dialog nhập tham số, `/` lọc nhanh, `Shift+?` mở dialog Help, `q` thoát.

---

### Lệnh hệ thống & tiện ích (Cả Linux, macOS, Windows)

#### 1. Mở trình quản lý tệp (`ii`, `open`)
```bash
ii                # Mở thư mục hiện tại bằng Explorer / Finder / xdg-open
ii ./src          # Mở thư mục hoặc tệp chỉ định
open .            # Hành vi y hệt trên cả Windows, macOS, Linux
```

#### 2. Kiểm tra ổ đĩa & dung lượng (`disk`)
```bash
disk              # Liệt kê các ổ đĩa / phân vùng chính (Used / Total, Free, Use%, thanh màu)
disk -a           # Giống `disk`
disk -a --all-fs  # Hiện thêm các phân vùng ảo / hệ thống (tmpfs, squashfs...)
disk -c           # Kiểm tra dung lượng thư mục đang đứng + top 10 mục con nặng nhất
disk -c ./target  # Kiểm tra dung lượng thư mục chỉ định
disk -c ./app.bin # Kiểm tra dung lượng 1 tệp cụ thể
disk -c -t 20     # Hiện top 20 mục con nặng nhất (`-t all` để hiện tất cả)
disk -c -s        # Chỉ in 1 dòng tổng (như `du -sh`)
disk -c -l -t 10  # Quét đệ quy tìm top 10 tệp (file) nặng nhất
```

#### 3. Tìm kiếm tiến trình (`pfind`)
In bảng viền nét liền gọn đẹp gồm: `Name | PID | CPU | RAM | GPU | Port`.
```bash
pfind                           # Top 30 tiến trình theo CPU
pfind -a                        # Hiện tất cả tiến trình
pfind -P                        # Chỉ hiện các tiến trình đang mở port lắng nghe (server)
pfind -p 4200                   # Tìm tiến trình đang chạy ở port 4200
pfind -p 4200 4201 8888         # Tìm theo nhiều port (cách bằng dấu cách)
pfind -p 4200,4201,8888         # Tìm theo nhiều port (cách bằng dấu phẩy)
pfind node                      # Fuzzy search theo tên tiến trình / command line
pfind "Node, vs code, coc coc"  # Tìm nhiều tên cùng lúc (hỗ trợ tên có khoảng trắng)
pfind node chrome               # Tìm nhiều tên (cách bằng dấu cách)
pfind -s ram -t 15              # Sắp xếp theo cpu|ram|pid|name, giới hạn số dòng
```

#### 4. Kill tiến trình & cây tiến trình con (`pkill`)
Diệt tiến trình mục tiêu **kèm toàn bộ tiến trình con**.
```bash
pkill 12345                     # Kill PID 12345 và toàn bộ tiến trình con
pkill 12345 67890 -9            # Force kill nhiều PID cùng lúc
pkill -p 8080                   # Kill tiến trình đang lắng nghe trên port 8080
pkill -p 4200 4201 8888         # Kill theo nhiều port (dấu cách hoặc dấu phẩy)
pkill "Node, vs code, coc coc"  # Kill theo nhiều tên tiến trình (khớp an toàn theo substring)
```

#### 5. Xem thông tin mạng gọn (`ipcfg`)
```bash
ipcfg             # Khung gọn chỉ hiện card đang chạy: IPv4, Subnet Mask, Gateway, DNS, IPv6
ipcfg -a          # Hiện tất cả card của hệ thống (ưu tiên card chính & thông tin hay dùng lên đầu, kèm MAC/MTU)
ipcfg -4          # In nhanh 1 dòng địa chỉ IPv4 chính
ipcfg -6          # In nhanh 1 dòng địa chỉ IPv6 chính
```

#### 6. Xoá màn hình (`cls`)
```bash
cls               # Xoá màn hình terminal trên cả Linux, macOS, Windows
```

---

### Bộ lệnh tắt cho Dev (Cả Linux, macOS, Windows)

| Nhóm | Lệnh | Tương đương |
|---|---|---|
| **Bun** | `bi` | `bun install` |
| **Bun** | `ba [-D] <pkg...>` | `bun add [-D] <pkg...>` |
| **Bun** | `bd <pkg...>` | `bun remove <pkg...>` |
| **Bun** | `br <script> [args...]` | `bun run <script> [args...]` |
| **Bun** | `bs` | `bun start` |
| **pnpm** | `pi` | `pnpm install` |
| **pnpm** | `pa [-D] <pkg...>` | `pnpm add [-D] <pkg...>` |
| **pnpm** | `pr <pkg...>` | `pnpm remove <pkg...>` |
| **npm** | `ns` | `npm start` |
| **npm** | `nb` | `npm run build` |
| **npm** | `nr <script> [args...]` | `npm run <script> [args...]` |
| **npm** | `na [-D] <pkg...>` | `npm add [-D] <pkg...>` |
| **Git** | `gst` | `git status` |
| **Git** | `gcl <repo> [dir]` | `git clone <repo> [dir]` |
| **Git** | `gcmm <msg>` | `git commit -m <msg>` |
| **Git** | `grc <ref>` | `git reset <ref>` |
| **Git** | `grhc <ref>` | `git reset --hard <ref>` |
| **Git** | `grho <branch>` | `git reset --hard origin/<branch>` |
| **Git** | `gmg <branch>` | `git merge <branch>` |
| **Git** | `gnb <branch>` | `git checkout -b <branch>` |
| **Git** | `gpl` / `gph` / `gfph` | `git pull` / `git push` / `git push -f` |
| **Git** | `lg` | `lazygit` |

---

### Bộ lệnh Unix cho Windows (17 lệnh)

Tự động link trên Windows cho `pwsh`, `pwsh7`, `cmd` (có thể chạy thử trên Linux/macOS qua `binx run <cmd>`):

| Lệnh | Cờ hỗ trợ & điểm nổi bật |
|---|---|
| `sudo` | Chạy lệnh với quyền Administrator (`sudo <cmd>`, `sudo -i` mở shell Admin, `sudo -n` cửa sổ riêng). Tự ưu tiên `gsudo` hoặc Windows 11 native `sudo`; mặc định dùng UAC `RunAs` kèm in kết quả `stdout`/`stderr` ngay trong terminal hiện tại. |
| `pwd` | In thư mục hiện tại 1 dòng (`-P`, tự bỏ tiền tố `\\?\` trên Windows). |
| `rm` | `-r`, `-R`, `-f`, `-rf`, `-v`, `-d`, `--`. Tự gỡ thuộc tính `readonly` khi có `-f` (xoá mượt `.git`) và chặn xoá nhầm `/` hay `C:\`. |
| `cat` | `-n`, `-b`, `-E`, đọc tệp & `stdin` dạng stream. |
| `grep` | `-i`, `-n`, `-r`/`-R` (tự bỏ `.git`), `-v`, `-c`, `-l`, `-F`, `-w`, `-H`/`-h`, hỗ trợ `^`, `$`, `\|` và tô màu. |
| `nano` | Tự tìm và chạy GNU `nano.exe` thật (trong Git for Windows `Git\usr\bin\nano.exe`, MSYS2, Scoop, Chocolatey, `PATH`), hoặc mở bằng Notepad qua `nano --notepad <file>`. |
| `ls`, `ll` | `-a`, `-l`, `-h`, `-1`, tô màu thư mục (`ll` = `ls -lah`). |
| `mkdir` | `-p`, `-v` (tạo thư mục lồng nhau). |
| `cp` | `-r`/`-R`, `-f`, `-v` (chép thư mục đệ quy). |
| `mv` | `-f`, `-v` (tự fallback copy + remove khi di chuyển khác ổ đĩa). |
| `touch` | Tạo tệp rỗng hoặc cập nhật thời gian sửa đổi. |
| `which` | Tìm đường dẫn thực thi trong `PATH` theo `PATHEXT` (`-a` in tất cả). |
| `head` | `-n <N>` / `-<N>` (mặc định 10 dòng). |
| `tail` | `-n <N>` / `-<N>`, `-f` (theo dõi log theo thời gian thực). |
| `wc` | `-l` (dòng), `-w` (từ), `-c` (byte). |
| `clear` | Xoá màn hình terminal. |

---

## Mẹo sau khi cài

Trên Linux/macOS, chạy `binx status` để kiểm tra các hàm/alias cũ trong `~/.zshrc` đang trùng với `binx` — xoá chúng đi để tăng tốc độ mở terminal tối đa.
