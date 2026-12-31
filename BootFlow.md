# Boot-flow proposal (not implemented)

Orbit does not currently implement the dual-branch boot and key handoff shown below. LunaOS's native target architecture uses one seL4 kernel; this diagram is retained only as an unimplemented proposal.

```mermaid
flowchart TD
    PowerOn["Power on"] --> Firmware["Firmware / bootloader"]
    Firmware --> LunaCore["LunaCore / seL4"]
    LunaCore -. planned authenticated boot .-> Services["Isolated native services"]
    LunaCore -. optional future guest only .-> LinuxGuest["Linux guest"]
    LinuxGuest -. optional .-> Satilite["Satilite Linux container launcher"]
```
