//! SigmaOS nice — faithful port of GNU coreutils nice(1).
//!
//! Replicates nice.c observable behaviour:
//!   - per-argument scan: `-N`/`-+N`/`--N` digit shortcut sets the
//!     adjustment, otherwise getopt_long("+n:") over the remainder
//!     (no permutation; stops at the first non-option).
//!   - adjustment via xstrtol base-10: overflow clamps silently,
//!     invalid/suffixed input -> `invalid adjustment ‘x’` rc 125;
//!     result clamped to [-39, 39] like setpriority.
//!   - adjustment without a command -> "a command must be given with
//!     an adjustment" + Try, rc 125; no args prints getpriority().
//!   - nice() failure: EACCES/EPERM warns and continues, other errno
//!     exits 125; execvp ENOENT -> 127, other -> 126.

#![forbid(unsafe_code)]

use std::env;
use std::ffi::OsString;
use std::io::Write;
use std::os::unix::process::ExitStatusExt;
use std::process::{exit, Command};

const NZERO: i64 = 20;
const MIN_ADJ: i64 = 1 - 2 * NZERO; // -39
const MAX_ADJ: i64 = 2 * NZERO - 1; //  39

const HELP: &str = "Usage: {P} [OPTION] [COMMAND [ARG]...]\n\
Run COMMAND with an adjusted niceness, which affects process scheduling.\n\
With no COMMAND, print the current niceness.  Niceness values range from\n\
-20 (most favorable to the process) to 19 (least favorable to the process).\n\
\n\
Mandatory arguments to long options are mandatory for short options too.\n\
  -n, --adjustment=N   add integer N to the niceness (default 10)\n\
      --help        display this help and exit\n\
      --version     output version information and exit\n\
\n\
NOTE: your shell may have its own version of nice, which usually supersedes\n\
the version described here.  Please refer to your shell's documentation\n\
for details about the options it supports.\n\
\n\
Exit status:\n\
  125  if the nice command itself fails\n\
  126  if COMMAND is found but cannot be invoked\n\
  127  if COMMAND cannot be found\n\
  -    the exit status of COMMAND otherwise\n\
\n\
GNU coreutils online help: <https://www.gnu.org/software/coreutils/>\n\
Full documentation <https://www.gnu.org/software/coreutils/nice>\n\
or available locally via: info '(coreutils) nice invocation'\n";

const VERSION: &str = "nice (GNU coreutils) 9.4\n\
Copyright (C) 2023 Free Software Foundation, Inc.\n\
License GPLv3+: GNU GPL version 3 or later <https://gnu.org/licenses/gpl.html>.\n\
This is free software: you are free to change and redistribute it.\n\
There is NO WARRANTY, to the extent permitted by law.\n\
\n\
Written by David MacKenzie.\n";

fn prog() -> String {
    env::args().next().unwrap_or_else(|| "nice".to_string())
}

fn try_help(p: &str) -> String {
    format!("Try '{p} --help' for more information.\n")
}

fn usage_err(p: &str, msg: &str) -> ! {
    let mut e = std::io::stderr().lock();
    let _ = writeln!(e, "{p}: {msg}");
    let _ = write!(e, "{}", try_help(p));
    exit(125);
}

fn fatal(p: &str, msg: &str) -> ! {
    let mut e = std::io::stderr().lock();
    let _ = writeln!(e, "{p}: {msg}");
    exit(125);
}

/// gnulib locale_quoting_style approximation for diagnostics.
fn quote_locale(s: &str) -> String {
    let utf8 = ["LC_ALL", "LC_CTYPE", "LANG"].iter().any(|v| {
        env::var(v)
            .map(|x| {
                let x = x.to_ascii_lowercase();
                !x.is_empty() && x != "c" && x != "posix"
            })
            .unwrap_or(false)
    });
    if utf8 {
        format!("‘{s}’")
    } else {
        format!("'{s}'")
    }
}

/// xstrtol base-10: Ok(Some(v)) parsed (clamped on overflow like GNU's
/// silent bring-to-range), Ok(None) invalid, Err never.
fn xstrtol_adj(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    let mut i = 0usize;
    while i < b.len() && (b[i] as char).is_ascii_whitespace() {
        i += 1;
    }
    let mut neg = false;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        neg = b[i] == b'-';
        i += 1;
    }
    let start = i;
    let mut v: i128 = 0;
    let mut any = false;
    while i < b.len() && b[i].is_ascii_digit() {
        any = true;
        v = (v * 10 + (b[i] - b'0') as i128).min(i64::MAX as i128 + 1);
        i += 1;
    }
    if !any {
        return None;
    }
    while i < b.len() && (b[i] as char).is_ascii_whitespace() {
        i += 1;
    }
    if i != b.len() {
        return None; // invalid suffix char
    }
    let _ = start;
    if neg {
        v = -v;
    }
    // overflow -> LONG_MAX/LONG_MIN equivalent; GNU then clamps anyway
    Some(v.clamp(i64::MIN as i128, i64::MAX as i128) as i64)
}

/// Resolve a long option name (after "--", before any '=') against
/// {adjustment, help, version} with getopt_long prefix rules.
/// Returns (canonical, had_eq_value) or prints the getopt diagnostic.
fn resolve_long(p: &str, raw: &str, eq_val: Option<&str>) -> (&'static str, Option<String>) {
    const NAMES: [&str; 3] = ["adjustment", "help", "version"];
    // exact match first
    if let Some(n) = NAMES.iter().find(|n| **n == raw) {
        return (
            match *n {
                "adjustment" => "adjustment",
                "help" => "help",
                _ => "version",
            },
            eq_val.map(str::to_string),
        );
    }
    // unique prefix
    let matches: Vec<&str> = NAMES
        .iter()
        .copied()
        .filter(|n| n.starts_with(raw))
        .collect();
    if matches.len() == 1 {
        let n = matches[0];
        return (
            match n {
                "adjustment" => "adjustment",
                "help" => "help",
                _ => "version",
            },
            eq_val.map(str::to_string),
        );
    }
    if matches.len() > 1 {
        let poss = matches
            .iter()
            .map(|n| format!("'--{n}'"))
            .collect::<Vec<_>>()
            .join(" ");
        usage_err(
            p,
            &format!("option '--{raw}' is ambiguous; possibilities: {poss}"),
        );
    }
    usage_err(p, &format!("unrecognized option '--{raw}'"));
}

fn main() {
    let p = prog();
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    // Option matching uses the lossy view; operands exec the raw OsString.
    let lossy: Vec<String> = args
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();

    let mut adjustment_given: Option<String> = None;
    let mut i = 0usize;
    // GNU scans argv left-to-right; each iteration either consumes the
    // -N digit shortcut or runs getopt_long on the tail.
    'outer: while i < args.len() {
        let s = &lossy[i];
        let sb = s.as_bytes();
        // -N / -+N / --N digit shortcut (s[0]=='-' && isdigit(s[1+..]))
        if sb.first() == Some(&b'-') && sb.len() > 1 {
            let dpos = 1 + usize::from(sb.get(1) == Some(&b'-') || sb.get(1) == Some(&b'+'));
            if sb.get(dpos).is_some_and(|c| c.is_ascii_digit()) {
                adjustment_given = Some(s[1..].to_string());
                i += 1;
                continue;
            }
        }
        // getopt_long("+n:") on args[i..]
        let mut j = i;
        while j < args.len() {
            let a = &lossy[j];
            if a == "--" {
                j += 1;
                i = j;
                break 'outer;
            }
            if !a.starts_with('-') || a == "-" {
                i = j;
                break 'outer; // '+' : stop at first non-option
            }
            if let Some(long) = a.strip_prefix("--") {
                let (raw, eq) = match long.split_once('=') {
                    Some((n, v)) => (n, Some(v)),
                    None => (long, None),
                };
                let (name, val) = resolve_long(&p, raw, eq);
                match name {
                    "help" => {
                        if val.is_some() {
                            usage_err(&p, &format!("option '--{name}' doesn't allow an argument"));
                        }
                        print!("{}", HELP.replace("{P}", &p));
                        return;
                    }
                    "version" => {
                        if val.is_some() {
                            usage_err(&p, &format!("option '--{name}' doesn't allow an argument"));
                        }
                        print!("{VERSION}");
                        return;
                    }
                    "adjustment" => {
                        let v = match val {
                            Some(v) => v,
                            None => {
                                j += 1;
                                if j >= args.len() {
                                    usage_err(&p, "option '--adjustment' requires an argument");
                                }
                                lossy[j].clone()
                            }
                        };
                        adjustment_given = Some(v);
                    }
                    _ => unreachable!(),
                }
                j += 1;
                continue;
            }
            // short option cluster, optstring "+n:"
            let chars: Vec<char> = a[1..].chars().collect();
            let mut k = 0usize;
            while k < chars.len() {
                match chars[k] {
                    'n' => {
                        let v = if k + 1 < chars.len() {
                            chars[k + 1..].iter().collect::<String>()
                        } else {
                            j += 1;
                            if j >= args.len() {
                                usage_err(&p, "option requires an argument -- 'n'");
                            }
                            lossy[j].clone()
                        };
                        adjustment_given = Some(v);
                        k = chars.len();
                    }
                    c => {
                        usage_err(&p, &format!("invalid option -- '{c}'"));
                    }
                }
                k += 1;
            }
            j += 1;
        }
        i = j;
        break;
    }

    let mut adjustment: i64 = 10;
    if let Some(given) = &adjustment_given {
        match xstrtol_adj(given) {
            Some(v) => adjustment = v.clamp(MIN_ADJ, MAX_ADJ),
            None => fatal(&p, &format!("invalid adjustment {}", quote_locale(given))),
        }
    }

    if i >= args.len() {
        if adjustment_given.is_some() {
            let mut e = std::io::stderr().lock();
            let _ = writeln!(e, "{p}: a command must be given with an adjustment");
            let _ = write!(e, "{}", try_help(&p));
            exit(125);
        }
        match rustix::process::getpriority_process(None) {
            Ok(n) => {
                println!("{n}");
                return;
            }
            Err(e) => fatal(&p, &format!("cannot get niceness: {e}")),
        }
    }

    match rustix::process::nice(adjustment as i32) {
        Ok(_) => {}
        Err(e) if e == rustix::io::Errno::PERM || e == rustix::io::Errno::ACCESS => {
            // perm-related errno: warn and continue to exec
            let mut er = std::io::stderr().lock();
            let _ = writeln!(er, "{p}: cannot set niceness: {e}");
        }
        Err(e) => fatal(&p, &format!("cannot set niceness: {e}")),
    }

    let cmd = args[i].clone();
    let cargs: Vec<OsString> = args[i + 1..].to_vec();
    let cmd_lossy = cmd.to_string_lossy().into_owned();
    match Command::new(&cmd).args(&cargs).status() {
        Ok(st) => {
            if let Some(c) = st.code() {
                exit(c);
            }
            if let Some(sig) = st.signal() {
                exit(128 + sig);
            }
            exit(1);
        }
        Err(e) => {
            let kind = e.kind();
            let errno = if kind == std::io::ErrorKind::NotFound {
                127
            } else {
                126
            };
            let msg = e.to_string();
            let msg = msg.split(" (os error").next().unwrap_or(&msg);
            let mut er = std::io::stderr().lock();
            let _ = writeln!(er, "{p}: {}: {msg}", quote_locale(&cmd_lossy));
            exit(errno);
        }
    }
}
