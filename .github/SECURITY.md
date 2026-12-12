# Security Policy

## Supported versions

| Component | Supported |
|-----------|-----------|
| Desktop app (Windows, macOS, Linux) | The latest release. Older versions get no fixes; the in-app updater moves you to the latest one. |
| Sync server (Docker image `ghcr.io/franciszekryszka/snippet-vault`) | The image of the latest release (`latest` tag). Pull it again after a release to get fixes. |
| `install.sh` and the provided `docker-compose.yml` | The versions on `main`. |

## Reporting a vulnerability

**Please don't open a public issue for a security problem.**

Report it privately through GitHub instead: open the repository's
**Security** tab and click **Report a vulnerability**. Only the maintainer can
see the report.

Helpful details:

- the affected component (desktop app, sync server, installer, release or
  update pipeline) and its version;
- steps to reproduce, or a proof of concept;
- what an attacker gains, and what they need first (network access, a valid
  token, local access, user interaction).

This is a personal project maintained on a best-effort basis. Reports are read
and answered as soon as possible. Once a fix is released, the advisory is
published and, if you want, you're credited.

## Scope

In scope:

- the sync server API: authentication, the token gate, separation between
  users of a multi-user (`SNIPVAULT_TOKENS`) server, input handling;
- the desktop app: Tauri IPC commands and capabilities, the webview (XSS, CSP),
  handling of data received from a sync server, storage of the sync token and
  AI key;
- the update channel: release signing and the `latest.json` updater manifest;
- `install.sh`, the `Dockerfile` and the provided compose files.

Out of scope (by design or documented):

- plain `http://` between the app and a sync server on a trusted home network.
  It's the documented default; put the server behind a TLS reverse proxy when
  you expose it more widely (see [`docs/self-hosting.md`](../docs/self-hosting.md));
- someone with a valid token changing that token's own library. On a
  single-token server, everyone with the token shares one library;
- attacks that already need full control of the user's machine or account;
- missing hardening with no concrete attack, and reports produced only by
  automated scanners without a demonstrated impact.

## Security model in short

- The sync server rejects every `/api` request without a valid bearer token. If
  no token is configured, it rejects all API requests unless the operator
  explicitly enables no-auth mode.
- The desktop app keeps the sync token and the AI key in the operating system's
  keyring; they never reach the webview.
- Updates are signed, and the app installs only updates whose signature matches
  the public key built into it.
- Dependencies are checked by `cargo audit`, `pnpm audit`, Dependabot and
  CodeQL.
