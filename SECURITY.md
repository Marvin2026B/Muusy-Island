# Security policy

## Supported versions

The current Windows installer ships the Rust preview and browser bridges 1.5.9. The original PowerShell application is archived.

## Reporting a vulnerability

Please use GitHub's private vulnerability reporting feature in the repository's
**Security** tab. Do not publish exploitable details in a public issue.

Include the affected version, reproduction steps, expected impact, and any
relevant logs with personal paths or media data removed.

## Local bridge boundary

The desktop host listens only on `127.0.0.1:8765`. Rust requires a versioned HTTP header for media endpoints and accepts browser origins from extension schemes, including Firefox. It does not authenticate local processes. It does not provide a remote API and must not be exposed through port
forwarding, a reverse proxy, or a firewall rule.

The project has no telemetry, remote backend, account system, or cloud storage.
The settings files contain local executable paths and are intentionally
excluded from Git and release archives.
