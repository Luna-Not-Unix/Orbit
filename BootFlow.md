# Planned LunaOS boot flow

The diagram below describes the intended design. Orbit does not currently implement these boot handoffs, key exchange, signature verification, Linux launch coordination, or syscall enforcement.

```mermaid
flowchart TD
    Start["Power on"] --> GRUB["GRUB"]
    GRUB --> LC["LunaCore / seL4"]
    GRUB --> LX["Linux"]

    subgraph LunaCore["Planned LunaCore flow"]
        LC --> SeL4["Start seL4"]
        SeL4 --> Decrypt["Unlock disk"]
        Decrypt --> SignKey["Authenticate and transfer key"]
        SignKey --> StartOrbit["Start Orbit services"]
        StartOrbit --> Verify["Verify Linux components"]
    end

    subgraph Linux["Planned Linux flow"]
        LX --> WaitKey["Receive authenticated key"]
        WaitKey --> LXDecrypt["Unlock disk"]
        LXDecrypt --> LoadKernel["Load Linux kernel"]
        LoadKernel --> OrbitED["Start OrbitED"]
        OrbitED --> SystemD["Start system services"]
    end

    SignKey -. future IPC .-> WaitKey
    StartOrbit -. future coordination .-> OrbitED
    Verify -. future verification .-> SystemD
```
