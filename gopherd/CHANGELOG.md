# Changelog

## 0.3.0 — 2026-12-23

- `--files <socket>`: the libraries' files from the site application (siteapp `--files-socket`) instead of folders:
  gopherd needs neither the libraries nor the keys of the store they are in, nor a way out of its network. Still only
  the files of the generator's list; one cut on the way ends where it broke, with a line in the log.

## 0.2.0 — 2026-12-21

- The PROXY protocol (HAProxy, versions 1 and 2) for a proxy in front of the Gopher port:
  `--proxy-from <CIDR,…>` (in the chart `gopher.proxyProtocol.trustedSources`, empty by
  default). A connection from those addresses must start with the header — none, a broken
  one, one longer than 512 bytes (version 1: 107) or one not in within 5 s, and it is closed
  with a warning; the client's address from it is the one in the log. Version 2 `LOCAL`,
  version 1 `UNKNOWN` and addresses other than IPv4 and IPv6 mean the connection's own
  peer; TLVs are skipped. A version 2 header is read by its length, nothing of the request
  after it. From any other address no header is looked for: its bytes are the request, as
  before. The health probe is still told by the connection's own address (loopback); a
  connection over `--max-conns` is turned away before its header, so its log line has the
  proxy's address.
- `--log-level` (debug, info, warn, error; the chart's `gopher.logLevel`): at `debug`, each
  proxied connection's peer and client.
- `--version`, and the version in the first log line.

## 0.1.0 — 2026-11-26

- The read-only Gopher server: menus, playlists and the libraries' listed files, every
  selector checked, symlinks resolved inside their root, limits on the request, time and
  connections, health checks only from the loopback address.
