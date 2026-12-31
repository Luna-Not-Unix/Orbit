#if canImport(Glibc)
import Glibc
#elseif canImport(Musl)
import Musl
#endif

func die(_ what: String) -> Never {
    perror(what)
    exit(1)
}

func writeFile(_ path: String, _ text: String) {
    if !tryWriteFile(path, text) { die("write \(path)") }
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
    cstrings(["PATH=/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin", "HOME=/root"])
}

let args = CommandLine.arguments

if args.count >= 5, args[1] == "--child", let waitFd = Int32(args[3]), waitFd >= 0 {
    runChild(root: args[2], waitFd: waitFd, cmd: Array(args[4...]))
} else if args.count >= 3 {
    var cmd = Array(args.dropFirst(2))
    let shareHostNetwork = cmd.first == "--share-host-network"
    if shareHostNetwork { cmd.removeFirst() }
    guard !cmd.isEmpty else {
        fputs("usage: orbit <rootfs> [--share-host-network] <command> [args...]\n", stderr)
        exit(2)
    }
    runParent(root: args[1], cmd: Array(cmd), shareHostNetwork: shareHostNetwork)
} else {
    print("usage: orbit <rootfs> [--share-host-network] <command> [args...]")
    exit(2)
}
