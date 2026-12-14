use crisp_guard::{idle_watch, inspect, process, report_json};
use std::process::{Command, ExitCode};
use std::time::Duration;

const HELP: &str = "crisp-guard: privacy and safety monitor for the Crisp browser

Watches a browser from outside, using Windows' own records. Sends no network
traffic of its own and never reads page content, history, cookies or passwords.

USAGE:
  crisp-guard inspect (--pid <PID> | --name <EXE>) [--ram-cap-mb <MB>] [--json <FILE>]
      Score a running browser: sandbox, exploit protections, memory, live
      connections and Google contact.

  crisp-guard idle --exe <PATH> [--seconds <N>] [--ram-cap-mb <MB>] [--json <FILE>] [-- <ARGS>...]
      Start a browser (pass a blank page and a throwaway profile in ARGS), leave it
      idle for N seconds (default 300), record every server it contacts by itself,
      then score it and close it.

OPTIONS:
  --ram-cap-mb <MB>   RAM cap to score memory against (default 1000)
  --json <FILE>       Also write the full report as JSON
  -h, --help          Show this help
  -V, --version       Show the version
";

struct Args {
    cmd: String,
    pid: Option<u32>,
    name: Option<String>,
    exe: Option<String>,
    seconds: u64,
    ram_cap_mb: f64,
    json: Option<String>,
    rest: Vec<String>,
}

fn parse(argv: &[String]) -> Result<Args, String> {
    let mut a = Args { cmd: String::new(), pid: None, name: None, exe: None, seconds: 300, ram_cap_mb: 1000.0, json: None, rest: Vec::new() };
    let mut it = argv.iter();
    while let Some(x) = it.next() {
        let mut val = |flag: &str| it.next().cloned().ok_or(format!("{flag} needs a value"));
        match x.as_str() {
            "--pid" => a.pid = Some(val("--pid")?.parse().map_err(|_| "--pid must be a number")?),
            "--name" => a.name = Some(val("--name")?),
            "--exe" => a.exe = Some(val("--exe")?),
            "--seconds" => a.seconds = val("--seconds")?.parse().map_err(|_| "--seconds must be a number")?,
            "--ram-cap-mb" => a.ram_cap_mb = val("--ram-cap-mb")?.parse().map_err(|_| "--ram-cap-mb must be a number")?,
            "--json" => a.json = Some(val("--json")?),
            "--" => {
                a.rest = it.cloned().collect();
                break;
            }
            c if a.cmd.is_empty() && !c.starts_with('-') => a.cmd = c.to_string(),
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(a)
}

fn print_summary(r: &crisp_guard::Report) {
    println!("{} (pid {})  score {}/100", r.root_name, r.root_pid, r.score.total);
    for c in &r.score.categories {
        let pts = if c.measured { format!("{:>5.1}/{:<4}", c.points, c.max) } else { "  not measured".to_string() };
        println!("  {:<24} {pts}  {}", c.name, c.detail);
    }
    println!("  processes: {}   memory: {:.0} MB   connections: {}   inspected in {} ms", r.processes.len(), r.total_private_working_set() as f64 / 1_048_576.0, r.endpoints.len(), r.took_ms);
    if let Some(i) = &r.idle {
        println!("  idle {} s, {} samples: {} server(s), UDP ports {:?}", i.seconds, i.samples, i.endpoints.len(), i.udp_ports);
        for e in &i.endpoints {
            println!("    {}:{} {} {}{}", e.remote, e.port, e.process, e.names.join(","), if e.google { "  [GOOGLE]" } else { "" });
        }
    }
}

fn run() -> Result<(), String> {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.is_empty() || argv.iter().any(|a| a == "-h" || a == "--help") {
        print!("{HELP}");
        return Ok(());
    }
    if argv.iter().any(|a| a == "-V" || a == "--version") {
        println!("crisp-guard {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let a = parse(&argv)?;
    let report = match a.cmd.as_str() {
        "inspect" => {
            let pid = match (a.pid, &a.name) {
                (Some(p), _) => p,
                (None, Some(n)) => {
                    let roots = process::roots_by_name(&process::snapshot(), n);
                    match roots.as_slice() {
                        [] => return Err(format!("no running process named {n}")),
                        [p] => *p,
                        many => return Err(format!("{} separate {n} processes ({many:?}); pick one with --pid", many.len())),
                    }
                }
                _ => return Err("inspect needs --pid or --name".into()),
            };
            inspect(pid, a.ram_cap_mb, None).ok_or(format!("process {pid} not found"))?
        }
        "idle" => {
            let exe = a.exe.ok_or("idle needs --exe")?;
            let mut child = Command::new(&exe).args(&a.rest).spawn().map_err(|e| format!("could not start {exe}: {e}"))?;
            let pid = child.id();
            let idle = idle_watch(pid, a.seconds, Duration::from_millis(250));
            let r = inspect(pid, a.ram_cap_mb, Some(idle));
            // Close the whole tree we started.
            let _ = Command::new("taskkill").args(["/PID", &pid.to_string(), "/T", "/F"]).output();
            let _ = child.wait();
            r.ok_or("browser exited before it could be inspected")?
        }
        "" => return Err("missing command: use inspect or idle (see --help)".into()),
        other => return Err(format!("unknown command: {other}")),
    };
    print_summary(&report);
    if let Some(path) = a.json {
        std::fs::write(&path, report_json(&report).pretty()).map_err(|e| format!("could not write {path}: {e}"))?;
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("crisp-guard: {e}");
            ExitCode::from(2)
        }
    }
}
