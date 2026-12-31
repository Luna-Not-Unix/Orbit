# LunaOS integration

## Boundary

LunaOS's target architecture has one seL4 kernel. `L4` is Orbit's current root-task prototype for that kernel; it is not a second kernel or an ORBIT service supervisor. `Satilite` is a separate Linux container launcher and is not part of LunaOS's native seL4 host path. Keep those roles separate when composing the system.

The current L4 policy manager stores and checks records from a serial UI. It does not load an executable, enforce a syscall policy, or exchange a key with Linux. Its disk access and UI are coupled to the root task, so this package cannot yet be delegated as a least-authority LunaOS service. Satilite is separately a Linux namespace launcher; it is not currently integrated with the seL4 capability graph and does not provide user namespaces, seccomp, or a supervisor for signal forwarding and child reaping.

## Reproducible checkout layout

The LunaOS build harness checks out Orbit and `seL4/rust-sel4` beside each other. Keep that layout for local builds and CI:

```text
sources/
  Orbit/
  rust-sel4/  # f631577eb7def6fe6fb57fcaf7b8fd61bf144fcc
```

The Cargo paths in `L4/Cargo.toml` resolve this sibling checkout. The bootstrap scripts use the same pinned upstream revision. LunaOS should retain its separate `step2.lock.json` source revision and blob checks: update those only after an Orbit change is committed and the existing clean-build plus positive/negative QEMU gates pass. Do not remove the lock or hash checks to make integration appear successful.

## Integration sequence

1. Build and boot the L4 root task through LunaOS's pinned Step 2 workflow. That verifies the root task starts and initializes its supplied VirtIO block device; it does not establish policy enforcement.
2. Keep capability-isolated service construction in LunaOS's separate Step 4 workspace. Do not add Linux namespaces or host cgroup controls to the seL4 task graph.
3. Before exposing policy decisions to an application, split the policy format and authenticated record verification into a small `no_std` library with no disk or UART dependencies. Let a narrow LunaOS broker own storage and send only verified policy results over a capability-limited IPC interface.
4. Add executable loading, digest calculation, policy enforcement, key provisioning, rollback protection, and service-fault tests as distinct, measured steps. A TUI result is not an enforcement decision.

## Local commands

At the parent directory containing both checkouts, Orbit's helper verifies or creates the pinned dependency checkout and builds the root-task ELF:

```sh
cd Orbit/L4
sh ./build.sh
```

For a full image and boot check, use the LunaOS Step 2 workflow with its pinned Nix, seL4, toolchain and QEMU inputs. The helper alone only builds the root-task ELF.
