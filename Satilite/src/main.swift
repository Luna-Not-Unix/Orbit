#if canImport(Glibc)
import Glibc
#elseif canImport(Musl)
import Musl
#endif

func die(_ what: String) -> Never {
    perror(what)
    exit(1)
}

func tryWriteFile(_ path: String, _ text: String) -> Bool {
    let fd = open(path, O_WRONLY | O_CLOEXEC)
    if fd < 0 { return false }
    defer { close(fd) }
    let ok = text.withCString { pointer in
        let count = Int(strlen(pointer))
        var written = 0
        while written < count {
            let result = write(fd, pointer.advanced(by: written), count - written)
            if result < 0 {
                if errno == EINTR { continue }
                return false
            }
            if result == 0 { return false }
            written += result
        }
        return true
    }
    return ok
}

func cstrings(_ a: [String]) -> [UnsafeMutablePointer<CChar>?] {
    var result: [UnsafeMutablePointer<CChar>?] = []
    result.reserveCapacity(a.count + 1)
    for value in a {
        guard let pointer = strdup(value) else {
            freeCstrings(result)
            die("strdup")
        }
        result.append(pointer)
    }
    result.append(nil)
    return result
}

func freeCstrings(_ values: [UnsafeMutablePointer<CChar>?]) {
    for value in values {
        if let value { free(value) }
    }
}

func cleanEnv() -> [UnsafeMutablePointer<CChar>?] {
    var values = ["PATH=/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"]
    if let account = getpwuid(getuid()), let home = account.pointee.pw_dir {
        values.append("HOME=" + String(cString: home))
    }
    return cstrings(values)
}

struct ContainerLimits {
    var memoryBytes: UInt64 = 200 * 1024 * 1024
    var cpuQuota: UInt64 = 50_000
    var cpuPeriod: UInt64 = 100_000
    var pids: UInt64 = 50
}

func usage() -> Never {
    fputs("usage: orbit <rootfs> [--share-host-network] [--memory-max BYTES] [--cpu-quota USEC] [--cpu-period USEC] [--pids-max COUNT] [--] <command> [args...]\n", stderr)
    exit(2)
}

let args = CommandLine.arguments

if args.count >= 5, args[1] == "--child", let waitFd = Int32(args[3]), waitFd >= 0 {
    runChild(root: args[2], waitFd: waitFd, cmd: Array(args[4...]))
} else if args.count >= 3 {
    var shareHostNetwork = false
    var limits = ContainerLimits()
    var commandStart = 2
    while commandStart < args.count {
        let option = args[commandStart]
        if option == "--" {
            commandStart += 1
            break
        } else if option == "--share-host-network" {
            shareHostNetwork = true
            commandStart += 1
        } else if option == "--memory-max", commandStart + 1 < args.count,
                  let value = UInt64(args[commandStart + 1]), value > 0 {
            limits.memoryBytes = value
            commandStart += 2
        } else if option == "--cpu-quota", commandStart + 1 < args.count,
                  let value = UInt64(args[commandStart + 1]), value > 0 {
            limits.cpuQuota = value
            commandStart += 2
        } else if option == "--cpu-period", commandStart + 1 < args.count,
                  let value = UInt64(args[commandStart + 1]), value > 0 {
            limits.cpuPeriod = value
            commandStart += 2
        } else if option == "--pids-max", commandStart + 1 < args.count,
                  let value = UInt64(args[commandStart + 1]), value > 0 {
            limits.pids = value
            commandStart += 2
        } else if option.hasPrefix("--") {
            usage()
        } else {
            break
        }
    }
    guard commandStart < args.count else { usage() }
    runParent(
        root: args[1],
        cmd: Array(args[commandStart...]),
        shareHostNetwork: shareHostNetwork,
        limits: limits
    )
} else {
    usage()
}
