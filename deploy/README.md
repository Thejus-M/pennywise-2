# deploy

Planned files (Phase 1 and Phase 6, see docs/PLAN.md):

- `pennywised.service`: hardened systemd unit (`LimitCORE=0`, `MemoryDenyWriteExecute=yes`,
  `LockPersonality=yes`, `ProtectSystem=strict`, credentials via `systemd-creds`).
- `pw-backup.service` + `pw-backup.timer`: nightly vault backup.
- `Caddyfile.lan`, `Caddyfile.vps`: TLS in front of the daemon (ADR 0006).
- `apparmor/bwrap-pennywise`: lets bwrap create user namespaces on Ubuntu 24.04.
- `restic.example`: offsite backup of the (encrypted) backup folder.

No Docker in v1: the bwrap sandbox needs the host.
