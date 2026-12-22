# Platform support

The GPUI UI is shared by all desktop targets, but the native integrations are
implemented per platform. The table below is the current source of truth; it is
kept in the repository so the README does not promise integrations that are not
available yet.

| Capability | Windows | Linux | macOS |
| --- | --- | --- | --- |
| GPUI window, playback, library, lyrics, queue | Supported | Supported | Builds/runs shared UI, **untested** |
| System tray | Supported (`tray-icon`) | Supported (StatusNotifierItem via `ksni`) | Not implemented |
| Media keys / OS media session | Supported (SMTC) | Supported (MPRIS) | Not implemented |
| System credential store | Supported (Credential Manager) | Supported (Secret Service) | Not implemented (falls back to config file) |
| Global shortcuts | Supported (`RegisterHotKey`) | Not implemented | Not implemented |
| Single instance activation | Supported | Supported (Unix socket) | No-op |
| Close-to-tray / session shutdown handling | Supported | Supported (session shutdown monitor) | Not implemented |

## macOS status

There is no macOS test device available for this project yet, so macOS is not a
verified platform. The shared GPUI UI code and font selection path include
macOS branches, but the native integrations listed as "Not implemented" above
have not been written or tested. Do not treat macOS as a supported desktop
target until those integrations and a real-device test pass are completed.

## Linux note

Global shortcuts are currently Windows-only. On Linux, desktop media keys work
through the MPRIS media session when the desktop environment routes them to
MPRIS. A future implementation can use the xdg-desktop-portal GlobalShortcuts
portal or a compositor-specific backend.
