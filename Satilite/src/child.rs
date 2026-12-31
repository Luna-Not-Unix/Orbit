use std::ffi::{CString, OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::ptr;

use crate::sys;

const DEVICES: [&str; 5] = ["null", "zero", "full", "random", "urandom"];

// Mounts a small private tmpfs on <root>/dev and bind-mounts a few safe devices into it.
fn setup_dev(root: &[u8]) {
    let dev = sys::path_cstring(root, "/dev");
    let mount_result = unsafe {
        libc::mount(
            c"tmpfs".as_ptr(),
            dev.as_ptr(),
            c"tmpfs".as_ptr(),
            libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC,
            c"mode=755,size=64k".as_ptr().cast(),
        )
    };
    if mount_result != 0 {
        sys::die("mount /dev tmpfs");
    }

    for name in DEVICES {
        let target = sys::path_cstring(root, &format!("/dev/{name}"));
        let fd = unsafe {
            libc::open(
                target.as_ptr(),
                libc::O_CREAT | libc::O_WRONLY,
                0o666 as libc::mode_t,
            )
        };
        if fd < 0 {
            let err = sys::errno();
            sys::die_errno(&format!("create {}", target.to_string_lossy()), err);
        }
        unsafe {
            libc::close(fd);
        }

        let source = CString::new(format!("/dev/{name}")).expect("device path has no NUL byte");
        if unsafe {
            libc::mount(
                source.as_ptr(),
                target.as_ptr(),
                ptr::null(),
                libc::MS_BIND,
                ptr::null(),
            )
        } != 0
        {
            let err = sys::errno();
            sys::die_errno(&format!("bind /dev/{name}"), err);
        }
    }
}

// Runs as PID 1 inside the new namespaces.
pub fn run_child(root: &OsStr, wait_fd: libc::c_int, cmd: &[OsString]) -> ! {
    // Wait until the parent has put us in the cgroup.
    let mut ready: u8 = 0;
    let mut bytes_read = unsafe { libc::read(wait_fd, (&mut ready as *mut u8).cast(), 1) };
    while bytes_read < 0 && sys::errno() == libc::EINTR {
        bytes_read = unsafe { libc::read(wait_fd, (&mut ready as *mut u8).cast(), 1) };
    }
    if bytes_read != 1 {
        let err = sys::errno();
        unsafe {
            libc::close(wait_fd);
        }
        sys::die_errno("wait for parent setup", err);
    }
    unsafe {
        libc::close(wait_fd);
    }
    if sys::close_extra_fds() != 0 {
        sys::die("close inherited file descriptors");
    }

    let root = root.as_bytes();
    let root_cstr = CString::new(root).unwrap_or_else(|_| {
        eprintln!("orbit: rootfs path contains a NUL byte");
        std::process::exit(2);
    });

    // 1. Stop mount changes leaking back to the host.
    if unsafe {
        libc::mount(
            ptr::null(),
            c"/".as_ptr(),
            ptr::null(),
            libc::MS_REC | libc::MS_PRIVATE,
            ptr::null(),
        )
    } != 0
    {
        sys::die("mount private");
    }

    // 2. pivot_root needs the new root to be a mount point.
    if unsafe {
        libc::mount(
            root_cstr.as_ptr(),
            root_cstr.as_ptr(),
            ptr::null(),
            libc::MS_BIND,
            ptr::null(),
        )
    } != 0
    {
        sys::die("bind root");
    }

    // 3. /proc and /dev, while the host's /dev is still visible.
    let proc_path = sys::path_cstring(root, "/proc");
    if unsafe {
        libc::mount(
            c"proc".as_ptr(),
            proc_path.as_ptr(),
            c"proc".as_ptr(),
            libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC,
            ptr::null(),
        )
    } != 0
    {
        sys::die("mount proc");
    }
    setup_dev(root);

    // 4. Hostname.
    if unsafe { libc::sethostname(c"orbit".as_ptr(), 5) } != 0 {
        sys::die("sethostname");
    }

    // 5. Swap the root, then throw the old one away.
    let old_root = sys::path_cstring(root, "/.old");
    if unsafe { libc::mkdir(old_root.as_ptr(), 0o700) } != 0 {
        sys::die("mkdir .old");
    }
    if sys::pivot_root(root_cstr.as_ptr(), old_root.as_ptr()) != 0 {
        sys::die("pivot_root");
    }
    if unsafe { libc::chdir(c"/".as_ptr()) } != 0 {
        sys::die("chdir");
    }
    if unsafe { libc::umount2(c"/.old".as_ptr(), libc::MNT_DETACH) } != 0 {
        sys::die("umount old root");
    }
    if unsafe { libc::rmdir(c"/.old".as_ptr()) } != 0 {
        sys::die("rmdir .old");
    }

    // 6. Remove powers last, since everything above needs them.
    if sys::clear_supplementary_groups() != 0 {
        sys::die("clear supplementary groups");
    }
    if sys::set_no_new_privs() != 0 {
        sys::die("no_new_privs");
    }
    if sys::drop_all_caps() != 0 {
        sys::die("drop caps");
    }
    if sys::lock_process() != 0 {
        sys::die("reset signal state and disable dumps");
    }

    let argv = sys::cstrings(cmd);
    let env = sys::clean_env();
    let argv_ptrs = sys::pointers(&argv);
    let env_ptrs = sys::pointers(&env);
    unsafe {
        libc::execve(
            argv_ptrs[0],
            argv_ptrs.as_ptr().cast::<*const libc::c_char>(),
            env_ptrs.as_ptr().cast::<*const libc::c_char>(),
        );
    }
    sys::die(&format!("exec {}", cmd[0].to_string_lossy()));
}
