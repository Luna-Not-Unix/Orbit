use std::ffi::{CStr, CString, OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::process;
use std::ptr;

use crate::ContainerLimits;
use crate::sys;

pub fn run_parent(
    program: &OsStr,
    root: &OsStr,
    cmd: &[OsString],
    share_host_network: bool,
    limits: &ContainerLimits,
) -> ! {
    if !root.as_bytes().starts_with(b"/") || cmd.is_empty() {
        eprintln!("orbit: rootfs must be an absolute path other than /, and command is required");
        process::exit(2);
    }

    let root_cstr = CString::new(root.as_bytes()).unwrap_or_else(|_| {
        eprintln!("orbit: rootfs path contains a NUL byte");
        process::exit(2);
    });
    let resolved = unsafe { libc::realpath(root_cstr.as_ptr(), ptr::null_mut()) };
    if resolved.is_null() {
        sys::die("resolve rootfs");
    }
    let root_path = unsafe { CStr::from_ptr(resolved).to_bytes().to_vec() };
    unsafe {
        libc::free(resolved.cast());
    }
    if root_path == b"/" {
        eprintln!("orbit: the host root cannot be used as a container rootfs");
        process::exit(2);
    }

    // 1. cgroup + limits
    let pid = unsafe { libc::getpid() };
    let cgroup = format!("/sys/fs/cgroup/orbit-{pid}");
    let cgroup_cstr = CString::new(cgroup.as_str()).expect("cgroup path has no NUL byte");
    let mkdir_result = unsafe { libc::mkdir(cgroup_cstr.as_ptr(), 0o755) };
    if mkdir_result != 0 {
        let err = sys::errno();
        sys::die_errno(&format!("mkdir {cgroup}"), err);
    }

    let limits_result = sys::try_write_file(
        &format!("{cgroup}/memory.max"),
        &limits.memory_bytes.to_string(),
    )
    .and_then(|()| {
        sys::try_write_file(
            &format!("{cgroup}/cpu.max"),
            &format!("{} {}", limits.cpu_quota, limits.cpu_period),
        )
    })
    .and_then(|()| sys::try_write_file(&format!("{cgroup}/pids.max"), &limits.pids.to_string()));
    if let Err(err) = limits_result {
        unsafe {
            libc::rmdir(cgroup_cstr.as_ptr());
        }
        sys::die_errno("configure cgroup limits", err);
    }

    // 2. new namespaces
    let mut flags =
        libc::CLONE_NEWNS | libc::CLONE_NEWUTS | libc::CLONE_NEWIPC | libc::CLONE_NEWPID;
    if !share_host_network {
        flags |= libc::CLONE_NEWNET;
    }
    if unsafe { libc::unshare(flags) } != 0 {
        let err = sys::errno();
        unsafe {
            libc::rmdir(cgroup_cstr.as_ptr());
        }
        sys::die_errno("unshare", err);
    }

    // 3. spawn ourselves as the child, with a pipe so it can wait
    let mut fds = [0 as libc::c_int; 2];
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        let err = sys::errno();
        unsafe {
            libc::rmdir(cgroup_cstr.as_ptr());
        }
        sys::die_errno("pipe2", err);
    }
    if unsafe { libc::fcntl(fds[0], libc::F_SETFD, 0 as libc::c_int) } < 0 {
        let err = sys::errno();
        unsafe {
            libc::close(fds[0]);
            libc::close(fds[1]);
            libc::rmdir(cgroup_cstr.as_ptr());
        }
        sys::die_errno("fcntl child pipe", err);
    }

    let mut child_args: Vec<OsString> = Vec::with_capacity(cmd.len() + 4);
    child_args.push(program.to_os_string());
    child_args.push(OsString::from("--child"));
    child_args.push(OsString::from_vec(root_path));
    child_args.push(OsString::from(fds[0].to_string()));
    child_args.extend(cmd.iter().cloned());

    let argv = sys::cstrings(&child_args);
    let env = sys::clean_env();
    let argv_ptrs = sys::pointers(&argv);
    let env_ptrs = sys::pointers(&env);

    let mut pid: libc::pid_t = 0;
    let spawn_result = unsafe {
        libc::posix_spawn(
            &mut pid,
            c"/proc/self/exe".as_ptr(),
            ptr::null(),
            ptr::null(),
            argv_ptrs.as_ptr(),
            env_ptrs.as_ptr(),
        )
    };
    if spawn_result != 0 {
        println!("spawn failed: {}", sys::error_string(spawn_result));
        unsafe {
            libc::rmdir(cgroup_cstr.as_ptr());
        }
        process::exit(1);
    }
    unsafe {
        libc::close(fds[0]);
    }

    // 4. put the child in the cgroup, then let it go
    if let Err(err) = sys::try_write_file(&format!("{cgroup}/cgroup.procs"), &pid.to_string()) {
        unsafe {
            libc::close(fds[1]);
        }
        let mut failed_status: libc::c_int = 0;
        while unsafe { libc::waitpid(pid, &mut failed_status, 0) } < 0
            && sys::errno() == libc::EINTR
        {}
        unsafe {
            libc::rmdir(cgroup_cstr.as_ptr());
        }
        sys::die_errno("write cgroup.procs", err);
    }

    let go: u8 = 1;
    let mut bytes_written = unsafe { libc::write(fds[1], (&go as *const u8).cast(), 1) };
    while bytes_written < 0 && sys::errno() == libc::EINTR {
        bytes_written = unsafe { libc::write(fds[1], (&go as *const u8).cast(), 1) };
    }
    if bytes_written != 1 {
        let err = sys::errno();
        unsafe {
            libc::close(fds[1]);
            libc::kill(pid, libc::SIGKILL);
            let mut failed_status: libc::c_int = 0;
            libc::waitpid(pid, &mut failed_status, 0);
            libc::rmdir(cgroup_cstr.as_ptr());
        }
        sys::die_errno("release child", err);
    }
    unsafe {
        libc::close(fds[1]);
    }

    // 5. wait and clean up
    let mut status: libc::c_int = 0;
    loop {
        let result = unsafe { libc::waitpid(pid, &mut status, 0) };
        if result < 0 {
            let err = sys::errno();
            if err == libc::EINTR {
                continue;
            }
            unsafe {
                libc::rmdir(cgroup_cstr.as_ptr());
            }
            sys::die_errno("waitpid", err);
        }
        break;
    }
    unsafe {
        libc::rmdir(cgroup_cstr.as_ptr());
    }

    if (status & 0x7f) == 0 {
        process::exit((status >> 8) & 0xff);
    }
    process::exit(128 + (status & 0x7f));
}
