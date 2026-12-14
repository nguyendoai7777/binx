# binx

[English](./README.md) | [Tiếng Việt](./README.vi.md)

**binx** is a single, zero-dependency Rust multi-call binary (~650 KB) that replaces slow shell aliases/functions and brings essential Unix commands to Windows — giving you near-zero shell startup time across **Linux, macOS, and Windows** (`zsh`, `bash`, `fish`, `pwsh`, `pwsh7`, `cmd`).

---

## Why binx?

- **Near-zero shell startup time**: Instead of loading dozens of shell functions in `~/.zshrc`, `~/.bashrc`, or `$PROFILE`, every command is a native executable entry in `$PATH` (`symlink` on Linux/macOS, zero-extra-space `hardlink` on Windows).
- **One binary, zero dependencies**: Built with pure Rust `std` (~650 KB stripped release binary). No runtime, no background daemon, no extra files.
- **Cross-platform consistency**: `ii .` and `open .` open Explorer / Finder / file manager identically on all 3 OSes; `disk`, `pfind`, `pkill`, `ipcfg`, and dev shortcuts (`gst`, `bi`, `ba`, `pi`, `nr`...) work the same everywhere.
- **Unix toolkit on Windows**: Brings native `rm -rf`, `cat`, `grep`, `pwd`, `ls`, `ll`, `mkdir -p`, `cp`, `mv`, `touch`, `head`, `tail`, `wc`, `which`, `nano`, `sudo`, `clear` to `pwsh`, `pwsh7`, and `cmd` — while leaving system coreutils untouched on Linux/macOS.
- **Built-in live completions**: Flag descriptions and filesystem path suggestions are compiled directly inside `binx __complete` and work with both native shells and **VS Code Terminal IntelliSense**.

---

## Prerequisites

- [Rust toolchain](https://rustup.rs/) (stable, edition 2024)
- Windows: MSVC Build Tools (standard Rust setup on Windows)

---

## Build

```bash
cd binx
cargo build --release
```

Output binary:
- **Linux / macOS**: `./target/release/binx`
- **Windows**: `.\target\release\binx.exe`

---

## Install & Uninstall

### Quick Install (1 command)

**Linux / macOS:**
```bash
./target/release/binx install
```

**Windows (PowerShell 7 / Windows PowerShell / cmd):**
```powershell
.\target\release\binx.exe install
```

### What `binx install` does automatically

1. Copies `binx` into the default bin directory:
   - Linux / macOS: `~/.local/bin`
   - Windows: `%USERPROFILE%\bin`
2. Links commands appropriate for your OS:
   - **Linux**: relative symlinks `<cmd> -> binx` for **31 commands** (system coreutils & `clear` are not overwritten).
   - **macOS**: relative symlinks `<cmd> -> binx` for **30 commands** (system `/usr/bin/open`, coreutils & `clear` are not overwritten).
   - **Windows**: NTFS hardlinks `<cmd>.exe` for **46 commands** (29 cross-platform + 17 Unix commands; keeps built-in `ii` and `cls`; no Admin required, 0 extra disk space).
3. Connects `PATH` and registers a 1-line completion hook inside a managed `# >>> binx >>>` block:
   - Linux / macOS: updates `~/.zshrc`, `~/.bashrc`, or `~/.config/fish/config.fish`.
   - Windows: updates User `Path` in `HKCU\Environment` (without `setx`'s 1024-char limit) and unaliases conflicting PowerShell built-ins (`rm`, `cat`, `pwd`, `ls`, `cp`, `mv`, `mkdir`) in both PowerShell 7 and Windows PowerShell 5.1 profiles.

Open a new terminal (or reload your shell profile) after installing.

### Install / Uninstall Options

```bash
binx install [--dir <path>] [--no-path] [--no-profile] [--force]
binx uninstall [--dir <path>] [--no-path] [--no-profile]
```

| Flag | Description |
|---|---|
| `--dir <path>` | Install into / uninstall from a custom directory |
| `--no-path` | Skip modifying `PATH` / shell rc files |
| `--no-profile` | (Windows) Skip updating PowerShell `$PROFILE` |
| `--force`, `-f` | Overwrite existing non-managed files in the target directory |

---

## Usage Guide

### Interactive TUI & Management Commands

```bash
binx                            # Launch lazygit-style interactive TUI (Commands, Processes, Disk, Network)
binx status [--dir <path>]      # Check install dir, PATH, links & shadowed aliases in ~/.zshrc
binx list                       # List all built-in commands
binx run <cmd> [args...]        # Run any built-in command directly without linking
binx hook <zsh|bash|fish|pwsh>  # Print the thin live-completion hook
binx --version                  # Print version
```

Inside `binx` TUI: `1`–`4` switch tabs, `Tab` switches pane focus, `Enter` runs (or opens the argument + live suggestion dialog), `a` always opens the argument dialog, `/` filters, `Shift+?` opens the Help dialog, `q` quits.

---

### System & Productivity Commands (All OSes)

#### 1. Open file manager (`ii`, `open`)
```bash
ii                # Open current directory in Explorer / Finder / xdg-open
ii ./src          # Open specific folder or file
open .            # Identical behavior across Windows, macOS, Linux
```

#### 2. Disk usage inspector (`disk`)
```bash
disk              # List main drives / partitions (Used / Total, Free, Use%, color bar)
disk -a           # Same as `disk`
disk -a --all-fs  # Include virtual/system filesystems (tmpfs, squashfs, etc.)
disk -c           # Check size of current directory + top 10 heaviest children
disk -c ./target  # Check size of a specific folder
disk -c ./app.bin # Check size of a single file
disk -c -t 20     # Show top 20 largest items (`-t all` to show all)
disk -c -s        # Summary only (1 line, like `du -sh`)
disk -c -l -t 10  # Find top 10 largest individual files recursively
```

#### 3. Process finder (`pfind`)
Displays a clean Unicode box table: `Name | PID | CPU | RAM | GPU | Port`.
```bash
pfind                           # Top 30 processes sorted by CPU
pfind -a                        # All processes
pfind -P                        # Only processes with open listening ports (servers)
pfind -p 4200                   # Find process listening on port 4200
pfind -p 4200 4201 8888         # Multiple ports (space-separated)
pfind -p 4200,4201,8888         # Multiple ports (comma-separated)
pfind node                      # Fuzzy search process name / command line
pfind "Node, vs code, coc coc"  # Multiple fuzzy queries (comma-separated, spaces supported)
pfind node chrome               # Multiple fuzzy queries (space-separated)
pfind -s ram -t 15              # Sort by cpu|ram|pid|name, limit rows
```

#### 4. Process tree & port killer (`pkill`)
Kills the target process **and all of its child processes**.
```bash
pkill 12345                     # Kill PID 12345 and its child tree
pkill 12345 67890 -9            # Force kill multiple PIDs
pkill -p 8080                   # Kill process(es) listening on port 8080
pkill -p 4200 4201 8888         # Kill by multiple ports (space- or comma-separated)
pkill "Node, vs code, coc coc"  # Kill by multiple process names (safe substring match)
```

#### 5. Clean network info (`ipcfg`)
```bash
ipcfg             # Clean card for active interface(s): IPv4, Subnet Mask, Gateway, DNS, IPv6
ipcfg -a          # All system interfaces (active first, most-used fields first, plus MAC/MTU)
ipcfg -4          # Print primary IPv4 address only (great for piping/copying)
ipcfg -6          # Print primary IPv6 address only
```

#### 6. Clear screen (`cls`)
```bash
cls               # Clear terminal screen on Linux, macOS, and Windows
```

---

### Developer Shortcuts (All OSes)

| Group | Command | Equivalent |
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

### Unix Toolkit for Windows (17 commands)

Automatically linked on Windows for `pwsh`, `pwsh7`, and `cmd` (also testable on Linux/macOS via `binx run <cmd>`):

| Command | Supported Flags & Highlights |
|---|---|
| `sudo` | Run with Administrator privileges (`sudo <cmd>`, `sudo -i` elevated shell, `sudo -n` new window). Uses `gsudo` or Windows 11 native `sudo` if available; otherwise built-in UAC `RunAs` with inline `stdout`/`stderr` capture. |
| `pwd` | Print current working directory (`-P` physical path, strips Windows `\\?\` prefix). |
| `rm` | `-r`, `-R`, `-f`, `-rf`, `-v`, `-d`, `--`. Automatically clears `readonly` flags on `-f` (deletes `.git` cleanly) and guards against removing `/` or `C:\`. |
| `cat` | `-n`, `-b`, `-E`, streams files and `stdin`. |
| `grep` | `-i`, `-n`, `-r`/`-R` (skips `.git`), `-v`, `-c`, `-l`, `-F`, `-w`, `-H`/`-h`, supports `^`, `$`, `\|`, and color highlights. |
| `nano` | Auto-locates real GNU `nano.exe` (Git for Windows `Git\usr\bin\nano.exe`, MSYS2, Scoop, Chocolatey, `PATH`), or `nano --notepad <file>`. |
| `ls`, `ll` | `-a`, `-l`, `-h`, `-1`, colored directories (`ll` = `ls -lah`). |
| `mkdir` | `-p`, `-v` (create nested directories). |
| `cp` | `-r`/`-R`, `-f`, `-v` (recursive directory copy). |
| `mv` | `-f`, `-v` (auto-fallbacks to copy+remove across different drives). |
| `touch` | Create empty file or update modified timestamp. |
| `which` | Locate executable in `PATH` respecting `PATHEXT` (`-a` for all matches). |
| `head` | `-n <N>` / `-<N>` (default 10 lines). |
| `tail` | `-n <N>` / `-<N>`, `-f` (follow log output). |
| `wc` | `-l` (lines), `-w` (words), `-c` (bytes). |
| `clear` | Clear terminal screen. |

---

## Post-Install Tip

Run `binx status` after installing on Linux/macOS to detect any old aliases/functions in `~/.zshrc` that are now handled by `binx`. Removing those duplicates will noticeably speed up your shell startup.
