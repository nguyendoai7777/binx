use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

pub fn cmd_cat(args: &[String]) -> ExitCode {
    let mut number_all = false;
    let mut number_nonblank = false;
    let mut show_ends = false;
    let mut files = Vec::new();

    for arg in args {
        if arg.starts_with('-') && arg.len() > 1 && arg != "-" {
            for ch in arg[1..].chars() {
                match ch {
                    'n' => number_all = true,
                    'b' => number_nonblank = true,
                    'E' | 'A' => show_ends = true,
                    _ => {
                        eprintln!("cat: invalid option -- '{ch}'");
                        return ExitCode::from(2);
                    }
                }
            }
        } else {
            files.push(arg.as_str());
        }
    }

    if files.is_empty() {
        files.push("-");
    }

    let mut stdout = io::stdout().lock();
    let mut line_no = 1usize;
    let mut had_error = false;

    for target in files {
        let res = if target == "-" {
            let stdin = io::stdin();
            stream_cat(
                stdin.lock(),
                &mut stdout,
                number_all,
                number_nonblank,
                show_ends,
                &mut line_no,
            )
        } else {
            match File::open(target) {
                Ok(file) => stream_cat(
                    BufReader::new(file),
                    &mut stdout,
                    number_all,
                    number_nonblank,
                    show_ends,
                    &mut line_no,
                ),
                Err(err) => Err(err),
            }
        };
        if let Err(err) = res {
            if err.kind() == io::ErrorKind::BrokenPipe {
                return ExitCode::SUCCESS;
            }
            eprintln!("cat: {target}: {err}");
            had_error = true;
        }
    }

    if had_error {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn stream_cat<R: BufRead, W: Write>(
    mut reader: R,
    writer: &mut W,
    number_all: bool,
    number_nonblank: bool,
    show_ends: bool,
    line_no: &mut usize,
) -> io::Result<()> {
    if !number_all && !number_nonblank && !show_ends {
        io::copy(&mut reader, writer)?;
        return Ok(());
    }
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            break;
        }
        let has_nl = line.ends_with('\n');
        let content = line.trim_end_matches(['\r', '\n']);
        if number_nonblank {
            if content.is_empty() {
                write!(writer, "      \t")?;
            } else {
                write!(writer, "{:>6}\t", *line_no)?;
                *line_no += 1;
            }
        } else if number_all {
            write!(writer, "{:>6}\t", *line_no)?;
            *line_no += 1;
        }
        write!(writer, "{content}")?;
        if show_ends {
            write!(writer, "$")?;
        }
        if has_nl {
            writeln!(writer)?;
        }
    }
    Ok(())
}

pub fn cmd_head(args: &[String]) -> ExitCode {
    let (count, files) = match parse_line_count_args("head", args) {
        Ok(v) => v,
        Err(code) => return code,
    };
    let targets = if files.is_empty() { vec!["-"] } else { files };
    let multi = targets.len() > 1;
    let mut had_error = false;
    let mut stdout = io::stdout().lock();

    for (idx, target) in targets.iter().enumerate() {
        if multi {
            if idx > 0 {
                let _ = writeln!(stdout);
            }
            let _ = writeln!(stdout, "==> {target} <==");
        }
        let res = if *target == "-" {
            head_reader(io::stdin().lock(), &mut stdout, count)
        } else {
            File::open(target).and_then(|f| head_reader(BufReader::new(f), &mut stdout, count))
        };
        if let Err(err) = res
            && err.kind() != io::ErrorKind::BrokenPipe
        {
            eprintln!("head: {target}: {err}");
            had_error = true;
        }
    }
    if had_error {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn head_reader<R: BufRead, W: Write>(mut reader: R, writer: &mut W, count: usize) -> io::Result<()> {
    let mut line = String::new();
    for _ in 0..count {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        writer.write_all(line.as_bytes())?;
    }
    Ok(())
}

pub fn cmd_tail(args: &[String]) -> ExitCode {
    let mut follow = false;
    let mut filtered = Vec::new();
    for arg in args {
        if arg == "-f" || arg == "--follow" {
            follow = true;
        } else {
            filtered.push(arg.clone());
        }
    }
    let (count, files) = match parse_line_count_args("tail", &filtered) {
        Ok(v) => v,
        Err(code) => return code,
    };
    let targets = if files.is_empty() { vec!["-"] } else { files };
    let multi = targets.len() > 1;
    let mut had_error = false;
    let mut stdout = io::stdout().lock();

    for (idx, target) in targets.iter().enumerate() {
        if multi {
            if idx > 0 {
                let _ = writeln!(stdout);
            }
            let _ = writeln!(stdout, "==> {target} <==");
        }
        let res = if *target == "-" {
            tail_reader(io::stdin().lock(), &mut stdout, count)
        } else {
            File::open(target).and_then(|f| tail_reader(BufReader::new(f), &mut stdout, count))
        };
        if let Err(err) = res
            && err.kind() != io::ErrorKind::BrokenPipe
        {
            eprintln!("tail: {target}: {err}");
            had_error = true;
        }
    }

    if follow && targets.len() == 1 && targets[0] != "-" {
        let _ = stdout.flush();
        drop(stdout);
        follow_file(targets[0]);
    }

    if had_error {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn tail_reader<R: BufRead, W: Write>(mut reader: R, writer: &mut W, count: usize) -> io::Result<()> {
    if count == 0 {
        return Ok(());
    }
    let mut ring: VecDeque<String> = VecDeque::with_capacity(count);
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        if ring.len() == count {
            ring.pop_front();
        }
        ring.push_back(line);
    }
    for line in ring {
        writer.write_all(line.as_bytes())?;
    }
    Ok(())
}

fn follow_file(path: &str) {
    let Ok(mut file) = File::open(path) else {
        return;
    };
    let Ok(mut pos) = file.seek(SeekFrom::End(0)) else {
        return;
    };
    let mut buf = [0u8; 4096];
    loop {
        thread::sleep(Duration::from_millis(200));
        if let Ok(meta) = fs::metadata(path)
            && meta.len() < pos
        {
            let _ = file.seek(SeekFrom::Start(0));
            pos = 0;
        }
        if let Ok(n) = file.read(&mut buf)
            && n > 0
        {
            pos += n as u64;
            let mut stdout = io::stdout();
            if stdout.write_all(&buf[..n]).is_err() || stdout.flush().is_err() {
                break;
            }
        }
    }
}

fn parse_line_count_args<'a>(
    cmd: &str,
    args: &'a [String],
) -> Result<(usize, Vec<&'a str>), ExitCode> {
    let mut count = 10usize;
    let mut files = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if arg == "-n" {
            let Some(val) = args.get(i + 1) else {
                eprintln!("{cmd}: option '-n' requires an argument");
                return Err(ExitCode::from(2));
            };
            count = val.parse().map_err(|_| {
                eprintln!("{cmd}: invalid line count '{val}'");
                ExitCode::from(2)
            })?;
            i += 2;
        } else if let Some(rest) = arg.strip_prefix("-n") {
            count = rest.parse().map_err(|_| {
                eprintln!("{cmd}: invalid line count '{rest}'");
                ExitCode::from(2)
            })?;
            i += 1;
        } else if arg.starts_with('-') && arg.len() > 1 && arg[1..].chars().all(|c| c.is_ascii_digit()) {
            count = arg[1..].parse().map_err(|_| ExitCode::from(2))?;
            i += 1;
        } else {
            files.push(arg);
            i += 1;
        }
    }
    Ok((count, files))
}

pub fn cmd_wc(args: &[String]) -> ExitCode {
    let mut show_l = false;
    let mut show_w = false;
    let mut show_c = false;
    let mut files = Vec::new();

    for arg in args {
        if arg.starts_with('-') && arg.len() > 1 {
            for ch in arg[1..].chars() {
                match ch {
                    'l' => show_l = true,
                    'w' => show_w = true,
                    'c' => show_c = true,
                    _ => {
                        eprintln!("wc: invalid option -- '{ch}'");
                        return ExitCode::from(2);
                    }
                }
            }
        } else {
            files.push(arg.as_str());
        }
    }
    if !show_l && !show_w && !show_c {
        show_l = true;
        show_w = true;
        show_c = true;
    }

    let targets = if files.is_empty() { vec!["-"] } else { files };
    let mut total = (0usize, 0usize, 0usize);
    let mut had_error = false;

    for target in &targets {
        let res = if *target == "-" {
            count_reader(io::stdin().lock())
        } else {
            File::open(target).and_then(|f| count_reader(BufReader::new(f)))
        };
        match res {
            Ok((l, w, c)) => {
                total.0 += l;
                total.1 += w;
                total.2 += c;
                let label = if *target == "-" { "" } else { *target };
                print_wc_row(l, w, c, label, show_l, show_w, show_c);
            }
            Err(err) => {
                eprintln!("wc: {target}: {err}");
                had_error = true;
            }
        }
    }
    if targets.len() > 1 {
        print_wc_row(total.0, total.1, total.2, "total", show_l, show_w, show_c);
    }
    if had_error {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn count_reader<R: BufRead>(mut reader: R) -> io::Result<(usize, usize, usize)> {
    let mut lines = 0usize;
    let mut words = 0usize;
    let mut bytes = 0usize;
    let mut buf = Vec::new();
    loop {
        buf.clear();
        let n = reader.read_until(b'\n', &mut buf)?;
        if n == 0 {
            break;
        }
        bytes += n;
        if buf.ends_with(b"\n") {
            lines += 1;
        }
        words += String::from_utf8_lossy(&buf).split_whitespace().count();
    }
    Ok((lines, words, bytes))
}

fn print_wc_row(l: usize, w: usize, c: usize, label: &str, sl: bool, sw: bool, sc: bool) {
    let mut parts = Vec::new();
    if sl {
        parts.push(format!("{l:>8}"));
    }
    if sw {
        parts.push(format!("{w:>8}"));
    }
    if sc {
        parts.push(format!("{c:>8}"));
    }
    if label.is_empty() {
        println!("{}", parts.join(" "));
    } else {
        println!("{} {label}", parts.join(" "));
    }
}
