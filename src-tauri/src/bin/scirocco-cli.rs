use std::path::PathBuf;
use std::process::{exit, Command};

use serde::Serialize;

use scirocco_lib::service::{self, Request};
use scirocco_lib::{config, wireguard};

#[derive(Serialize)]
struct StatusReport {
    service: &'static str,
    tunnel: &'static str,
    handshake_age_secs: Option<u64>,
    rx_bytes: u64,
    tx_bytes: u64,
}

fn help() {
    println!(
        "scirocco {}\n\n\
         USAGE:\n  \
         scirocco status [--json]\n  \
         scirocco service install|uninstall|start|stop|restart|status\n  \
         scirocco upgrade [path-to-setup.exe]\n",
        env!("CARGO_PKG_VERSION")
    );
}

fn report() -> StatusReport {
    let live = service::ping();
    let stats = service::call(&Request::Show {
        name: config::TUNNEL_NAME.to_string(),
    })
    .ok()
    .and_then(|response| response.stats);

    StatusReport {
        service: if live { "running" } else { "stopped" },
        tunnel: if stats.is_some() {
            "connected"
        } else {
            "disconnected"
        },
        handshake_age_secs: stats.as_ref().and_then(wireguard::handshake_age),
        rx_bytes: stats.as_ref().map(|s| s.rx_bytes).unwrap_or(0),
        tx_bytes: stats.as_ref().map(|s| s.tx_bytes).unwrap_or(0),
    }
}

fn status(rest: &[String]) -> i32 {
    let value = report();
    if rest.iter().any(|arg| arg == "--json") {
        match serde_json::to_string_pretty(&value) {
            Ok(text) => println!("{text}"),
            Err(err) => {
                eprintln!("could not encode status: {err}");
                return 1;
            }
        }
        return 0;
    }

    println!("service   {}", value.service);
    println!("tunnel    {}", value.tunnel);
    match value.handshake_age_secs {
        Some(age) => println!("handshake {age}s ago"),
        None => println!("handshake -"),
    }
    println!("rx        {} bytes", value.rx_bytes);
    println!("tx        {} bytes", value.tx_bytes);
    0
}

fn find_service_exe() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let bin_name = if cfg!(windows) {
        "scirocco-service.exe"
    } else {
        "scirocco-service"
    };
    let mut dir = exe.parent()?.to_path_buf();
    for _ in 0..3 {
        let candidate = dir.join(bin_name);
        if candidate.is_file() {
            return Some(candidate);
        }
        match dir.parent() {
            Some(parent) => dir = parent.to_path_buf(),
            None => break,
        }
    }
    None
}

fn run_service_flag(flag: &str) -> i32 {
    let Some(service_exe) = find_service_exe() else {
        eprintln!("scirocco-service binary not found next to or above this CLI");
        return 1;
    };
    match Command::new(&service_exe).arg(flag).status() {
        Ok(status) if status.success() => 0,
        Ok(status) => status.code().unwrap_or(1),
        Err(err) => {
            eprintln!("could not run {}: {err}", service_exe.display());
            1
        }
    }
}

fn service_cmd(rest: &[String]) -> i32 {
    match rest.first().map(String::as_str) {
        Some("install") => run_service_flag("--install"),
        Some("uninstall") => run_service_flag("--uninstall"),
        Some("start") => run_service_flag("--start"),
        Some("stop") => run_service_flag("--stop"),
        Some("restart") => run_service_flag("--restart"),
        Some("status") => {
            println!(
                "{} is {}",
                service::SERVICE_NAME,
                if service::ping() { "running" } else { "not answering" }
            );
            0
        }
        _ => {
            help();
            2
        }
    }
}

fn find_installer() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let mut dir = exe.parent()?.to_path_buf();
    for _ in 0..2 {
        if let Ok(entries) = std::fs::read_dir(&dir) {
            let mut candidates: Vec<(std::time::SystemTime, PathBuf)> = entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| {
                    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                    name.starts_with("Scirocco_") && name.ends_with("-setup.exe")
                })
                .map(|path| {
                    let mtime = path
                        .metadata()
                        .and_then(|meta| meta.modified())
                        .unwrap_or(std::time::UNIX_EPOCH);
                    (mtime, path)
                })
                .collect();
            candidates.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            if let Some((_, found)) = candidates.pop() {
                return Some(found);
            }
        }
        match dir.parent() {
            Some(parent) => dir = parent.to_path_buf(),
            None => break,
        }
    }
    None
}

fn upgrade(rest: &[String]) -> i32 {
    let installer = match rest.first() {
        Some(path) => PathBuf::from(path),
        None => match find_installer() {
            Some(path) => path,
            None => {
                eprintln!("no Scirocco setup found next to this binary - pass the path explicitly");
                return 1;
            }
        },
    };

    if !installer.is_file() {
        eprintln!("{} does not exist", installer.display());
        return 1;
    }

    println!("running {} silently", installer.display());
    match Command::new(&installer).arg("/S").status() {
        Ok(status) if status.success() => 0,
        Ok(status) => {
            eprintln!("installer exited with {status}");
            1
        }
        Err(err) => {
            eprintln!("could not run {}: {err}", installer.display());
            1
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.split_first() {
        None => {
            help();
            0
        }
        Some((command, rest)) => match command.as_str() {
            "status" => status(rest),
            "service" => service_cmd(rest),
            "upgrade" => upgrade(rest),
            "help" | "--help" | "-h" => {
                help();
                0
            }
            "--version" | "-V" => {
                println!("scirocco {}", env!("CARGO_PKG_VERSION"));
                0
            }
            other => {
                eprintln!("unknown command: {other}");
                help();
                2
            }
        },
    };
    exit(code);
}
