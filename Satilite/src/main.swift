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
    let fd = open(path, O_WRONLY)
    if fd < 0 { die("open \(path)") }
    defer { close(fd) }
    let n = text.withCString { write(fd, $0, strlen($0)) }
    if n < 0 { die("write \(path)") }
}

func cstrings(_ a: [String]) -> [UnsafeMutablePointer<CChar>?] {
    a.map { strdup($0) } + [nil]
}

func cleanEnv() -> [UnsafeMutablePointer<CChar>?] {
    cstrings(["PATH=/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin", "HOME=/root", "TERM=xterm"])
}

let args = CommandLine.arguments

if args.count >= 5, args[1] == "--child" {
    runChild(root: args[2], waitFd: Int32(args[3])!, cmd: Array(args[4...]))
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
