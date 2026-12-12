# 0006 — Caddy in front of the daemon

Status: accepted (2026-12-10)

## Context
The app must run on a home LAN or Tailscale and on a public VPS.

## Decision
Caddy terminates TLS (ACME on a VPS, internal CA or tailscale serve on the LAN). pennywised listens on 127.0.0.1 or a unix socket and trusts X-Forwarded-For only from the proxy. Built-in rustls stays an option for single-binary installs.

## Consequences
- deploy/ ships Caddyfile.lan and Caddyfile.vps.
- No Docker in v1: the bwrap sandbox needs the host. systemd is the supported path.
