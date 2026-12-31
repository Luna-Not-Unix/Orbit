#if canImport(Glibc)
import Glibc
#elseif canImport(Musl)
import Musl
#endif

func runParent(root: String, cmd: [String], shareHostNetwork: Bool, limits: ContainerLimits) {
    guard root.hasPrefix("/"), !cmd.isEmpty else {
        fputs("orbit: rootfs must be an absolute path other than /, and command is required\n", stderr)
        exit(2)
    }
    guard let resolvedRoot = root.withCString({ realpath($0, nil) }) else { die("resolve rootfs") }
    let rootPath = String(cString: resolvedRoot)
    free(resolvedRoot)
    guard rootPath != "/" else {
        fputs("orbit: the host root cannot be used as a container rootfs\n", stderr)
        exit(2)
    }

    // 1. cgroup + limits
    let cg = "/sys/fs/cgroup/orbit-\(getpid())"
    if mkdir(cg, 0o755) != 0 { die("mkdir \(cg)") }
    guard tryWriteFile(cg + "/memory.max", String(limits.memoryBytes)),
          tryWriteFile(cg + "/cpu.max", "\(limits.cpuQuota) \(limits.cpuPeriod)"),
          tryWriteFile(cg + "/pids.max", String(limits.pids)) else {
        rmdir(cg)
        die("configure cgroup limits")
    }

    // 2. new namespaces
    var flags = CLONE_NEWNS | CLONE_NEWUTS | CLONE_NEWIPC | CLONE_NEWPID
    if !shareHostNetwork { flags |= CLONE_NEWNET }
    if unshare(flags) != 0 {
        rmdir(cg)
        die("unshare")
    }

    // 3. spawn ourselves as the child, with a pipe so it can wait
    var fds: [Int32] = [0, 0]
    if pipe2(&fds, O_CLOEXEC) != 0 {
        rmdir(cg)
        die("pipe2")
    }
    if fcntl(fds[0], F_SETFD, 0) < 0 {
        close(fds[0])
        close(fds[1])
        rmdir(cg)
        die("fcntl child pipe")
    }

    var pid: pid_t = 0
    let argv = cstrings([CommandLine.arguments[0], "--child", rootPath, String(fds[0])] + cmd)
    let env = cleanEnv()
    defer {
        freeCstrings(argv)
        freeCstrings(env)
    }
    let rc = posix_spawn(&pid, "/proc/self/exe", nil, nil, argv, env)
    if rc != 0 {
        print("spawn failed:", String(cString: strerror(rc)))
        rmdir(cg)
        exit(1)
    }
    close(fds[0])

    // 4. put the child in the cgroup, then let it go
    if !tryWriteFile(cg + "/cgroup.procs", String(pid)) {
        close(fds[1])
        var failedStatus: Int32 = 0
        while waitpid(pid, &failedStatus, 0) < 0 && errno == EINTR {}
        rmdir(cg)
        die("write cgroup.procs")
    }
    var go: UInt8 = 1
    var bytesWritten = write(fds[1], &go, 1)
    while bytesWritten < 0 && errno == EINTR {
        bytesWritten = write(fds[1], &go, 1)
    }
    if bytesWritten != 1 {
        close(fds[1])
        kill(pid, SIGKILL)
        var failedStatus: Int32 = 0
        _ = waitpid(pid, &failedStatus, 0)
        rmdir(cg)
        die("release child")
    }
    close(fds[1])

    // 5. wait and clean up
    var status: Int32 = 0
    while waitpid(pid, &status, 0) < 0 {
        if errno == EINTR { continue }
        rmdir(cg)
        die("waitpid")
    }
    rmdir(cg)
    if (status & 0x7f) == 0 {
        exit(Int32((status >> 8) & 0xff))
    }
    exit(Int32(128 + (status & 0x7f)))
}
