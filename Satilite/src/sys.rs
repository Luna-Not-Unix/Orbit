use std::ffi::{CStr, CString, OsStr, OsString};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::process;
use std::ptr;

pub fn errno() -> libc::c_int {
    io::Error::last_os_error()
        .raw_os_error()
        .unwrap_or(libc::EIO)
}

pub fn error_string(err: libc::c_int) -> String {
    unsafe {
        let message = libc::strerror(err);
        if message.is_null() {
            format!("Unknown error {err}")
        } else {
            CStr::from_ptr(message).to_string_lossy().into_owned()
        }
    }
}

pub fn die_errno(what: &str, err: libc::c_int) -> ! {
    eprintln!("{what}: {}", error_string(err));
    process::exit(1);
}

pub fn die(what: &str) -> ! {
    die_errno(what, errno());
}

fn cstring(value: &OsStr) -> CString {
    CString::new(value.as_bytes()).unwrap_or_else(|_| {
        eprintln!("orbit: argument contains a NUL byte");
        process::exit(2);
    })
}

pub fn cstrings(values: &[OsString]) -> Vec<CString> {
    values.iter().map(|value| cstring(value)).collect()
}

pub fn pointers(values: &[CString]) -> Vec<*mut libc::c_char> {
    let mut pointers: Vec<*mut libc::c_char> = values
        .iter()
        .map(|value| value.as_ptr() as *mut libc::c_char)
        .collect();
    pointers.push(ptr::null_mut());
    pointers
}

pub fn path_cstring(root: &[u8], suffix: &str) -> CString {
    let mut path = Vec::with_capacity(root.len() + suffix.len());
    path.extend_from_slice(root);
    path.extend_from_slice(suffix.as_bytes());
    CString::new(path).unwrap_or_else(|_| {
        eprintln!("orbit: rootfs path contains a NUL byte");
        process::exit(2);
    })
}

// Minimal child environment: only PATH and the invoking user's HOME.
pub fn clean_env() -> Vec<CString> {
    let mut values = vec![
        CString::new("PATH=/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin").expect("static cstring"),
    ];
    unsafe {
        let account = libc::getpwuid(libc::getuid());
        if !account.is_null() {
            let home = (*account).pw_dir;
            if !home.is_null() {
                let mut entry = b"HOME=".to_vec();
                entry.extend_from_slice(CStr::from_ptr(home).to_bytes());
                if let Ok(entry) = CString::new(entry) {
                    values.push(entry);
                }
            }
        }
    }
    values
}

pub fn try_write_file(path: &str, text: &str) -> Result<(), libc::c_int> {
    let path = CString::new(path).map_err(|_| libc::EINVAL)?;
    let fd = unsafe { libc::open(path.as_ptr(), libc::O_WRONLY | libc::O_CLOEXEC) };
    if fd < 0 {
        return Err(errno());
    }

    let bytes = text.as_bytes();
    let mut written = 0usize;
    let mut result = Ok(());
    while written < bytes.len() {
        let count =
            unsafe { libc::write(fd, bytes[written..].as_ptr().cast(), bytes.len() - written) };
        if count < 0 {
            let err = errno();
            if err == libc::EINTR {
                continue;
            }
            result = Err(err);
            break;
        }
        if count == 0 {
            result = Err(libc::EIO);
            break;
        }
        written += count as usize;
    }

    unsafe {
        libc::close(fd);
    }
    result
}

pub fn pivot_root(new_root: *const libc::c_char, put_old: *const libc::c_char) -> libc::c_int {
    unsafe { libc::syscall(libc::SYS_pivot_root, new_root, put_old) as libc::c_int }
}

pub fn set_no_new_privs() -> libc::c_int {
    unsafe {
        libc::prctl(
            libc::PR_SET_NO_NEW_PRIVS,
            1 as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
        )
    }
}

#[repr(C)]
struct CapabilityHeader {
    version: u32,
    pid: libc::c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CapabilityData {
    effective: u32,
    permitted: u32,
    inheritable: u32,
}

pub fn drop_all_caps() -> libc::c_int {
    unsafe {
        if libc::prctl(
            libc::PR_CAP_AMBIENT,
            libc::PR_CAP_AMBIENT_CLEAR_ALL as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
        ) < 0
            && errno() != libc::EINVAL
        {
            return -1;
        }

        for cap in 0..64 {
            if libc::prctl(
                libc::PR_CAPBSET_READ,
                cap as libc::c_ulong,
                0 as libc::c_ulong,
                0 as libc::c_ulong,
                0 as libc::c_ulong,
            ) < 0
            {
                if errno() == libc::EINVAL {
                    break;
                }
                return -1;
            }
            if libc::prctl(
                libc::PR_CAPBSET_DROP,
                cap as libc::c_ulong,
                0 as libc::c_ulong,
                0 as libc::c_ulong,
                0 as libc::c_ulong,
            ) < 0
            {
                return -1;
            }
        }

        let header = CapabilityHeader {
            version: 0x2008_0522,
            pid: 0,
        };
        let data = [CapabilityData {
            effective: 0,
            permitted: 0,
            inheritable: 0,
        }; 2];

        libc::syscall(libc::SYS_capset, &header, data.as_ptr()) as libc::c_int
    }
}

pub fn close_extra_fds() -> libc::c_int {
    if unsafe { libc::syscall(libc::SYS_close_range, 3u32, u32::MAX, 0u32) } == 0 {
        return 0;
    }
    let err = errno();
    if err != libc::ENOSYS && err != libc::EINVAL {
        return -1;
    }

    let mut limit: libc::rlimit = unsafe { std::mem::zeroed() };
    if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) } != 0 {
        return -1;
    }

    let mut end = limit.rlim_cur;
    if end == libc::RLIM_INFINITY || end > 1_048_576 {
        end = 1_048_576;
    }

    let mut fd: libc::c_int = 3;
    while (fd as libc::rlim_t) < end {
        if unsafe { libc::close(fd) } != 0 && errno() != libc::EBADF {
            return -1;
        }
        fd += 1;
    }
    0
}

pub fn clear_supplementary_groups() -> libc::c_int {
    unsafe { libc::setgroups(0, ptr::null()) }
}

pub fn lock_process() -> libc::c_int {
    unsafe {
        let mut empty: libc::sigset_t = std::mem::zeroed();
        if libc::sigemptyset(&mut empty) != 0
            || libc::sigprocmask(libc::SIG_SETMASK, &empty, ptr::null_mut()) != 0
        {
            return -1;
        }

        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = libc::SIG_DFL;
        if libc::sigemptyset(&mut action.sa_mask) != 0 {
            return -1;
        }

        for signal in 1..=64 {
            if signal == libc::SIGKILL || signal == libc::SIGSTOP {
                continue;
            }
            if libc::sigaction(signal, &action, ptr::null_mut()) != 0 && errno() != libc::EINVAL {
                return -1;
            }
        }

        libc::prctl(
            libc::PR_SET_DUMPABLE,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
        )
    }
}
