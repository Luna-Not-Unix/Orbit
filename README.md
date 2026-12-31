# Orbit

Orbit currently contains two separate components. They do not exchange keys or coordinate boot.

## Satilite Linux container launcher

`Satilite` starts a process in new mount, UTS, IPC, PID, and (by default) network namespaces. It pivots into an existing root filesystem, mounts private `/proc` and `/dev`, applies cgroup v2 limits, closes inherited file descriptors, clears supplementary groups, resets inherited signal state, disables process dumps, sets `no_new_privs`, and drops Linux capabilities before executing the command. Linux release builds and CLI argument validation run in GitHub Actions.

Build the launcher with Rust on Linux:

```sh
cd Satilite
cargo build --release --locked
```

Run it with a root filesystem directory:

```sh
orbit /path/to/rootfs --memory-max 209715200 --cpu-quota 50000 --cpu-period 100000 --pids-max 50 /bin/sh
```

The defaults are 200 MiB of memory, half a CPU, and 50 processes. Override them with the options shown above. Host networking is opt-in with `--share-host-network`. The launcher needs permission to create cgroups and namespaces. Deploy the cross-compiled `aarch64` binary to the Pi with:

```sh
rustup target add aarch64-unknown-linux-musl
make deploy
```

`HOST` defaults to `bhuvan@raspi.local` and `DEST` to `~/LunaProject/Orbit`; override them or `TARGET` on the command line if needed.

## L4 seL4 policy manager

`L4` is an AArch64 seL4 root task for the QEMU `virt` machine. It initializes a VirtIO block device and a serial policy manager. At startup, enter a 64-byte master key as 128 hexadecimal characters; the key is not compiled into the image. Policy records contain an executable SHA-256, an allowlist for syscall IDs 0 through 3583, and an HMAC-SHA-256 integrity tag.

Prepare the pinned seL4 Rust dependency and build the root-task ELF:

```sh
cd L4
sh ./bootstrap.sh
sh ./build.sh
```

On Windows, use `bootstrap.ps1` and `build.ps1`. The dependency revision is pinned in those scripts. The build produces a root-task binary; it does not produce a bootable seL4 image or ISO.

The policy manager stores and reads policy records. Orbit does not yet load application binaries, verify their hashes against these records at execution, enforce syscall policy, or pass keys between seL4 and Linux. The boot coordination described in [BootFlow.md](BootFlow.md) is a design plan, not implemented behavior.

Satilite is also not a complete production container runtime: it does not configure seccomp, user namespaces, a read-only root filesystem, or a service supervisor that forwards signals and reaps child processes. Its namespace and cgroup setup requires host privileges and compatible cgroup v2 delegation. Validate the host kernel, root filesystem, and privilege model before deploying it with untrusted workloads.
