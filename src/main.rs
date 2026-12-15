#![forbid(unsafe_code)]
use std::env;
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help") {
        println!("Usage: nice [OPTION]... [COMMAND [ARG]...]\n\nRun COMMAND with an adjusted niceness, which affects process scheduling.\nWith no COMMAND, print the current niceness.  Niceness values range from\n-20 (most favorable to the process) to 19 (least favorable to the process).\n\n  -n, --adjustment=N   add integer N to the niceness (default 10)\n      --help        display this help and exit\n      --version     output version information and exit");
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|a| a == "--version") {
        println!("nice (SigmaOS) 0.1.0");
        return ExitCode::SUCCESS;
    }
    let mut adj: i32 = 10;
    let mut i = 0;
    let mut cmd_idx = None;
    while i < args.len() {
        let a = &args[i];
        match a.as_str() {
            "-n" | "--adjustment" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    eprintln!("nice: option requires an argument -- '{a}'");
                    eprintln!("Try 'nice --help' for more information.");
                    return ExitCode::from(125);
                };
                match v.parse::<i32>() {
                    Ok(n) => adj = n,
                    Err(_) => {
                        eprintln!("nice: invalid adjustment '{v}'");
                        return ExitCode::from(125);
                    }
                }
            }
            s if s.starts_with("--adjustment=") => {
                let v = &s["--adjustment=".len()..];
                match v.parse::<i32>() {
                    Ok(n) => adj = n,
                    Err(_) => {
                        eprintln!("nice: invalid adjustment '{v}'");
                        return ExitCode::from(125);
                    }
                }
            }
            s if s.starts_with("-n") && s.len() > 2 => {
                let v = &s[2..];
                match v.parse::<i32>() {
                    Ok(n) => adj = n,
                    Err(_) => {
                        eprintln!("nice: invalid adjustment '{v}'");
                        return ExitCode::from(125);
                    }
                }
            }
            s if s.starts_with('-') && s.len() > 1 => {
                eprintln!("nice: invalid option -- '{}'", &s[1..2]);
                eprintln!("Try 'nice --help' for more information.");
                return ExitCode::from(125);
            }
            _ => {
                cmd_idx = Some(i);
                break;
            }
        }
        i += 1;
    }
    if cmd_idx.is_none() {
        // print niceness — read /proc/self/stat field 19 (nice)
        if let Ok(stat) = std::fs::read_to_string("/proc/self/stat") {
            // fields after comm: state ppid ... nice is field 19 (index 18 after comm)
            if let Some(rparen) = stat.rfind(')') {
                let rest = &stat[rparen + 2..];
                let fields: Vec<&str> = rest.split_whitespace().collect();
                // fields[0]=state(3), so nice=field19 -> index 16
                if let Some(n) = fields.get(16) {
                    println!("{}", n.parse::<i32>().unwrap_or(0));
                    return ExitCode::SUCCESS;
                }
            }
        }
        println!("0");
        return ExitCode::SUCCESS;
    }
    // Apply niceness adjustment in this process before spawning; children inherit it.
    match rustix::process::nice(adj) {
        Ok(_) => {}
        Err(rustix::io::Errno::PERM) => {
            eprintln!("nice: cannot set niceness: Permission denied");
        }
        Err(e) => {
            eprintln!("nice: cannot set niceness: {e}");
            return ExitCode::from(125);
        }
    }
    let idx = cmd_idx.unwrap();
    let cmd = &args[idx];
    let cmd_args = &args[idx + 1..];
    let mut c = Command::new(cmd);
    c.args(cmd_args);
    match c.status() {
        Ok(st) => st
            .code()
            .map(|c| ExitCode::from(c as u8))
            .unwrap_or(ExitCode::from(1)),
        Err(e) => {
            eprintln!("nice: '{cmd}': {e}");
            ExitCode::from(127)
        }
    }
}
