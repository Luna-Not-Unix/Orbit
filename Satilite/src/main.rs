mod child;
mod parent;
mod sys;

use std::env;
use std::ffi::{OsStr, OsString};
use std::process;

#[cfg(not(target_os = "linux"))]
compile_error!("Satilite supports Linux only");

struct ContainerLimits {
    memory_bytes: u64,
    cpu_quota: u64,
    cpu_period: u64,
    pids: u64,
}

impl Default for ContainerLimits {
    fn default() -> Self {
        Self {
            memory_bytes: 200 * 1024 * 1024,
            cpu_quota: 50_000,
            cpu_period: 100_000,
            pids: 50,
        }
    }
}

fn usage() -> ! {
    eprintln!(
        "usage: orbit <rootfs> [--share-host-network] [--memory-max BYTES] [--cpu-quota USEC] [--cpu-period USEC] [--pids-max COUNT] [--] <command> [args...]"
    );
    process::exit(2);
}

fn positive_u64(value: &OsStr) -> Option<u64> {
    value
        .to_str()?
        .parse::<u64>()
        .ok()
        .filter(|value| *value > 0)
}

fn main() {
    let args: Vec<OsString> = env::args_os().collect();

    if args.len() >= 5 && args[1] == "--child" {
        let wait_fd = args[3]
            .to_str()
            .and_then(|value| value.parse::<libc::c_int>().ok())
            .filter(|value| *value >= 0);
        if let Some(wait_fd) = wait_fd {
            child::run_child(&args[2], wait_fd, &args[4..]);
        }
    }

    if args.len() < 3 {
        usage();
    }

    let mut share_host_network = false;
    let mut limits = ContainerLimits::default();
    let mut command_start = 2;

    while command_start < args.len() {
        let option = &args[command_start];
        match option.to_str() {
            Some("--") => {
                command_start += 1;
                break;
            }
            Some("--share-host-network") => {
                share_host_network = true;
                command_start += 1;
            }
            Some("--memory-max") => {
                let Some(value) = args
                    .get(command_start + 1)
                    .and_then(|value| positive_u64(value))
                else {
                    usage();
                };
                limits.memory_bytes = value;
                command_start += 2;
            }
            Some("--cpu-quota") => {
                let Some(value) = args
                    .get(command_start + 1)
                    .and_then(|value| positive_u64(value))
                else {
                    usage();
                };
                limits.cpu_quota = value;
                command_start += 2;
            }
            Some("--cpu-period") => {
                let Some(value) = args
                    .get(command_start + 1)
                    .and_then(|value| positive_u64(value))
                else {
                    usage();
                };
                limits.cpu_period = value;
                command_start += 2;
            }
            Some("--pids-max") => {
                let Some(value) = args
                    .get(command_start + 1)
                    .and_then(|value| positive_u64(value))
                else {
                    usage();
                };
                limits.pids = value;
                command_start += 2;
            }
            Some(value) if value.starts_with("--") => usage(),
            _ => break,
        }
    }

    if command_start >= args.len() {
        usage();
    }

    let program = args[0].clone();
    parent::run_parent(
        &program,
        &args[1],
        &args[command_start..],
        share_host_network,
        &limits,
    );
}
