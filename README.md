# Orbit

Orbit's `Satilite` component is a Linux container launcher written in Swift. It is a standalone Linux utility; it is not currently a LunaOS seL4 service or part of LunaOS's native boot path.

## Build

Use Swift 6.4.4 on Linux:

```sh
cd Satilite
swift build -c release
```

## Run

```sh
orbit /path/to/rootfs --memory-max 209715200 --cpu-quota 50000 --cpu-period 100000 --pids-max 50 /bin/sh
```

The default limits are 200 MiB of memory, half a CPU, and 50 processes. Set `--share-host-network` only when the container needs the host network. Orbit requires permission to create cgroups and namespaces. It resolves the rootfs path and rejects the host root directory.

Deployment requires an explicit host and destination:

```sh
make deploy HOST=user@host DEST=/remote/orbit SDK=aarch64-swift-linux-musl
```

## Current security boundary

Satilite creates mount, UTS, IPC, PID and network namespaces, pivots into the supplied rootfs, mounts restricted `/proc` and private `/dev`, applies cgroup v2 limits, closes inherited file descriptors, sets `no_new_privs`, and drops Linux capabilities before `exec`.

This is a Linux namespace container, not a VM or a seL4 capability sandbox. LunaOS currently targets a single seL4 kernel with ORBIT services in user space; Satilite is not integrated into that native service graph. See [BootFlow.md](BootFlow.md) for the status of the older boot-flow proposal.
