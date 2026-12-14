# Changelog

All notable changes to SnipVault are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

Each released version corresponds to a `v*` git tag and a GitHub Release with
signed desktop installers and an updater `latest.json`. Going forward, every new
feature, change, fix, or security update should be added here — under
`[Unreleased]` while in progress, then moved into a dated version section when it
ships.

## [Unreleased]

## [4.2.1] — 2026-12-14

### Fixed
- **macOS: builds are now signed with a stable certificate** ([#29](https://github.com/FranciszekRyszka/Snippet-Vault/issues/29)),
  so the Local Network permission survives updates; see
  `docs/macos-signing.md`. 4.2.0 was meant to be the first signed version,
  but its certificate import failed silently and it shipped ad-hoc signed.
  The release build now fails if the certificate can't be imported, and
  checks the signature of the built app before publishing.

  **One-time step on macOS:** this is the first signed version, so macOS sees
  it as a new app. After installing it, open System Settings → Privacy &
  Security → Local Network and switch SnipVault off and on (or allow it when
  asked). Later updates keep the permission.

## [4.2.0] — 2026-12-13

### Added
- **Optional encryption of the local library** (Settings → Encryption). The
  database file is encrypted with SQLCipher (AES-256) using a random key kept
  in the system keychain, so there's no password to remember. Backups of an
  encrypted library are encrypted too, and backups restore across encrypted and
  plain libraries in both directions. An encrypted library and its backups open
  only on the device that holds the key; sync and JSON export keep working as
  a portable copy. Turning encryption off converts the file back to plain
  SQLite. Backups made before encrypting stay unencrypted.
- **macOS: "Open Local Network settings" button.** When sync fails because
  macOS's Local Network privacy control blocks SnipVault (`os error 65`), the
  error in Settings and in the first-run setup now has a button that opens
  System Settings → Privacy & Security → Local Network directly.

### Security
- **Leaner, patched sync-server image.** The Docker image no longer ships npm
  and npx, which the server never runs and which carried most of the image's
  known vulnerabilities, and it applies Debian security updates at build time
  instead of waiting for a new base image.
- **Container scanning.** The sync-server Docker image is now scanned with
  Trivy when its inputs change and weekly, so known vulnerabilities in the
  base image's system packages show up in the repository's Security tab.
- **Security policy** (`.github/SECURITY.md`): supported versions, how to
  report a vulnerability privately through GitHub, and what is in scope.
- **Sync server: auth rate limiting can no longer be bypassed or turned against
  you.** Failed logins were counted per client using `X-Forwarded-For`, which a
  client can set itself, so the limit could be dodged and a valid client could
  be locked out. The header is now trusted only with `SNIPVAULT_TRUST_PROXY=1`
  (set it behind a reverse proxy), and a valid token of 32+ characters is never
  throttled. Shorter tokens trigger a startup warning.
- **Sync server: unauthenticated mode is protected from other websites.** With
  `SNIPVAULT_ALLOW_NO_AUTH=1` (and in `next dev`), a page the user visited could
  add or change entries, or read the library via DNS rebinding. The server now
  answers only to `localhost`, IP addresses and `SNIPVAULT_ALLOWED_HOSTS`, and
  refuses cross-site writes. Writes with a non-JSON body get `415` in all modes.
- **Sync server: input limits on every write.** Create, update and restore now
  share the sync endpoint's size and type checks, and a far-future `updated_at`
  is clamped so it can't pin a record above all later edits.
- **Sync server: security headers** (`X-Frame-Options`, `nosniff`,
  `Referrer-Policy`, a frame-blocking CSP).
- **Desktop: the AI key never reaches the webview.** Requests to the AI
  provider are now made by the Rust side, which refuses to send the key over
  plain `http://` to a public host (local and private-network servers such as
  Ollama still work).
- **Desktop: the quick-capture window can only search, create and copy
  snippets.** App commands are now granted per window; previously every window
  could call every command.
- **Desktop: file paths and the sync token stay out of the webview.** Creating,
  opening, backing up and restoring a database now open the native file dialog
  from Rust and use only the file picked there (restore also confirms in a
  native dialog), so the backend no longer accepts a path from the page. Sync
  requests are made from Rust with the token from the OS credential store; the
  UI only ever sees the server URL. The webview no longer has file-dialog or
  HTTP-plugin access at all. A sync server that redirects (e.g. http → https)
  now reports the new address instead of following it.
- **Next.js 16.4.2 → 16.4.6.** Fixes seven moderate advisories: cross-user
  cache disclosure/poisoning with `use cache`, an SVG rejection bypass in image
  optimization, HttpOnly cookie exposure on Edge routes, and cross-client
  response injection in self-hosted deployments. Update the sync server image.
- **Dev tooling:** vitest 4.1.12 and vite 8.4.2 (path traversal and code
  injection in the vitest mocker, launch-editor command execution on Windows,
  `server.fs` bypasses); postcss-selector-parser 6.1.6 (CPU exhaustion).
- **Desktop: bundled SQLite 3.53 → 3.54.1 (rusqlite 0.32 → 0.44, now via
  SQLCipher, see Changed).** Fixes
  CVE-2026-119375 (RUSTSEC-2026-0459): opening a crafted database file
  together with a mismatched `-wal` file could return leftover process memory
  in query results. Reachable through *Use existing database* and *Restore from
  backup*. `cargo audit` now reports no vulnerabilities.
- **Sync server: bundled SQLite 3.53 → 3.54.1** (`better-sqlite3` 12.10 →
  13.2), the same CVE-2026-119375 fix the desktop app got. Requires Node 22+.
- **No more waived audit findings.** The build-time advisories previously
  ignored in `pnpm audit` (postcss, picomatch, yaml) are fixed by updating
  those packages, and the two `quick-xml` advisories ignored in `cargo audit`
  no longer apply. CI now audits all npm dependencies (dev tooling included)
  and fails on any Rust or npm vulnerability.
- **Sync server container hardened.** `docker-compose.yml` and the compose
  file `install.sh` generates now run the server with a read-only root
  filesystem, `tmpfs` for its scratch paths, all Linux capabilities dropped
  and `no-new-privileges`. The base image moves to `node:26-slim` (Node 26
  LTS) and is pinned by digest; Dependabot tracks the digest so security
  patches still arrive, while moves to a new Node major stay manual.
- **Desktop: no `'unsafe-inline'` for scripts in the CSP.** Tauri adds a hash
  for each inline script in the bundled pages at build time, so `script-src
  'self'` still runs the app's own bootstrap scripts while any injected inline
  script is blocked. (`style-src` keeps `'unsafe-inline'` for React `style`
  attributes.)
- **CI: third-party actions pinned to commit SHAs** in every workflow
  (`pnpm/action-setup`, `dtolnay/rust-toolchain`), so a moved tag can't change
  what runs in CI or the release build.
- **Rust dependencies refreshed (`cargo update`).** Fixes RustSec advisories in
  `serde_json` (stack overflow on untrusted input, RawValue validation),
  `url` (stack overflow in `Url::origin()`), `cookie` (nonce reuse after fork)
  and `quinn-udp` (receive-loop spin).

### Changed
- Tauri 2.11 → 2.13 with its plugins (dialog 2.9, http 2.10, opener 2.7,
  process 2.4, updater 2.14, global-shortcut 2.4), updated together on the Rust
  and JS sides so their versions stay matched.
- Dependency updates: Rust `dirs` 5 → 7.
- Desktop: date handling moved from the unmaintained `chrono` crate to `jiff`
  (already used by Tauri); stored timestamps are unchanged.
- CI, security audit and release builds run on Node 26 LTS (was Node 22),
  matching the sync server's Docker image. Running the server without Docker
  still needs Node 22+ (the docs said 20+, below `better-sqlite3`'s minimum).
- TypeScript 5.7 → 7.0 (the native compiler) for type checking; Next.js
  16.5 runs it during `next build`. No code changes were needed.
- Desktop: SQLite now comes from SQLCipher 4.21 (SQLite 3.54.1), which reads
  and writes plain databases exactly as before. Building on Windows needs
  Strawberry Perl (see `docs/TAURI_BUILD.md`).

### Fixed
- **macOS: sync to a LAN server failing with "No route to host (os error 65)"**
  ([#29](https://github.com/FranciszekRyszka/Snippet-Vault/issues/29)). The
  cause is macOS's Local Network privacy control. The app was only ad-hoc
  signed, so the permission silently stopped applying after an update. The
  error message now explains how to restore access. Signing the macOS builds
  with a stable certificate was set up in this release, but importing the
  certificate failed during the build and the failure was ignored, so the
  4.2.0 macOS builds are still ad-hoc signed. Fixed in 4.2.1.

### Removed
- **40 unused JS packages and 49 unused frontend files.** The app uses
  three of the generated shadcn/ui components (`command`, `dialog`,
  `hover-card`); the rest, their Radix/form/carousel/date-picker packages,
  and unreferenced packages (`zod`, `@hookform/resolvers`, `swr`, `date-fns`,
  `@tailwindcss/postcss`, the now Rust-only `@tauri-apps/plugin-dialog` and
  `@tauri-apps/plugin-http`) are gone. Smaller install and attack surface; no
  behaviour change.

## [4.1.0] — 2026-10-23

### Security
- **Next.js 16.3.8 → 16.4.2 (critical).** Fixes two unauthenticated remote code
  execution advisories (Image Optimization API with SVGs, and `use cache`) and a
  Server Actions denial of service. Update the sync server image promptly.
- **Rust TLS certificate validation.** Updated `rustls-webpki` (0.103.16) and
  `webpki-roots` / `webpki-root-certs` (1.0.11) so distrusted intermediate
  certificates are no longer accepted.
- **Brute-force limit can't be dodged with a forged `X-Forwarded-For`.** The sync
  server now uses the last forwarded hop, which the reverse proxy sets, instead of
  the first one, which the client controls.
- **Release pipeline hardening.** Third-party GitHub Actions in the release and
  server-image workflows are pinned to commit SHAs, and the audit and test
  workflows run with a read-only token.
- **Tighter file permissions.** `install.sh` now restricts an existing `.env` to
  `600`, and on macOS and Linux the desktop app writes `config.json` as
  owner-only.
- **Defence in depth.** Markdown links hiding `javascript:` behind control
  characters are stripped. `?sort=constructor` and similar values no longer cause
  a 500 error. The server no longer sends `X-Powered-By: Next.js`.

## [4.0.2] — 2026-10-18

### Changed
- **Sync connection errors explain themselves.** When the app can't reach the
  sync server, it now checks each step itself (DNS lookup, TCP connect, then the
  HTTP request with its full error chain) and adds the result to the message.
  Before, it only showed the generic "error sending request for url". This makes
  causes like a macOS Local Network denial, a wrong DNS answer, or a proxy visible.

## [4.0.1] — 2026-10-18

### Fixed
- **macOS: can't connect to a sync server on the local network.** The app now
  declares `NSLocalNetworkUsageDescription`, so newer macOS versions (macOS 27)
  ask for Local Network permission instead of silently blocking the connection.
  The connection failed even when the server worked fine from Terminal or a
  browser.
- **More useful "Couldn't reach the server" errors.** Sync connection failures
  now include the underlying network error, not just the generic message.

### Security
- **Next.js 16.2.11 → 16.3.8.** Fixes several advisories in Next.js: SSRF in
  image optimization, SSG/ISR cache poisoning, and App Router information
  disclosure. It also pulls in sharp 0.35.5, which has its own security fixes.
  This affects the sync server; the desktop app is a static export.
- **Build-time CSS tooling is out of the production dependencies.** Removed the
  unused `autoprefixer` and moved `tailwindcss-animate` to `devDependencies`, so
  their dependencies (browserslist, nanoid, postcss-selector-parser, braces, …)
  no longer end up in the server image. Refreshed the lockfile to pick up patched
  transitive versions. `pnpm audit --prod` is clean again.
- **Rust dependency advisories.** Updated `h2` (0.4.20), `quinn-proto` (0.11.19)
  and `rustls` (0.23.46) to fix denial-of-service and TLS handshake advisories.
  The updater plugin no longer builds its unused `zip` feature, which removes
  `zip` 4.6.1 and its path-traversal and permission advisories. Update bundles are
  raw installers or macOS `.tar.gz`, so the feature was never used.
  `cargo audit` is clean again.

## [4.0.0] — 2026-08-15

### Added
- **AI assistant (opt-in, desktop, bring-your-own-key).** Add a key for an
  OpenAI-compatible API in **Settings → AI assistant** to unlock **Improve**,
  **Suggest title**, and **Suggest tags** in the prompt editor. Works with OpenAI
  or any compatible endpoint (a proxy, or a local server like Ollama / LM Studio
  — just change the base URL). The key is stored in the OS keyring; it&rsquo;s
  entirely off until you add one, and using it sends the prompt text you act on to
  the configured provider.
- **Syntax-highlighting code editor.** Editing a **code snippet** now uses a
  CodeMirror editor with per-language highlighting and line numbers, matching the
  highlighted read view. Prompts keep the plain text area (better for prose and
  the `{{variable}}` hints).
- **Full-text search (FTS5).** The default search now runs on a SQLite FTS5
  index instead of `LIKE` scans: it's fast at any library size, tokenized (so it
  ranks and prefix-matches words), and — new — it now also **searches the prompt
  body**, not just the title/description/tags/model. The index is kept current
  automatically on every edit and sync. The **Title** and **Tags** search modes
  keep their exact substring behavior.
- **Import from Claude and Gemini.** Alongside the existing ChatGPT importer, you
  can now drop a **Claude** data export (`conversations.json`) or a **Gemini**
  Google Takeout "My Activity" export — each conversation/prompt becomes an entry,
  tagged and filed into a per-source collection (**Claude** / **Gemini**) just
  like ChatGPT imports.
- **Conflict visibility.** When a sync overwrites a prompt you'd edited on this
  device with a newer version from another device, the previous local version is
  now **saved to that prompt's History** instead of being silently dropped — and
  a notice tells you how many prompts this happened to, so you can recover the old
  text from **History** if needed. Applies to both the desktop sync and the
  self-hosted server merge.
- **Backup frequency (desktop).** The launch auto-backup is no longer fixed at
  once a day — **Settings → Library** now lets you choose **every launch / daily /
  weekly / monthly**. Existing auto-backup users keep the daily cadence.
- **Per-prompt icons.** Give a prompt an emoji **icon** that shows before its
  title in the list and detail view — pick from a quick row or type any emoji in
  the editor. Like color, it's a sync-safe visual tag that travels through
  export/import and isn't part of version history. (ChatGPT imports are stamped
  with 💬.)
- **Public `GET /api/version` (server).** A token-free probe that returns
  `{ name, version }` with no database access, so a monitor, a script, or the
  desktop connect flow can check which server build is running (and whether it's
  up to date) without a token. The version is inlined at build from
  `package.json`. Set `SNIPVAULT_HIDE_VERSION=1` to return only the identity.

## [3.6.0] — 2026-08-15

### Added
- **Collections (folders).** Group your library by assigning each prompt a
  single free-form **collection** (e.g. `Work`, `Marketing`, `Personal`) in the
  editor, with autocomplete over the collections you already use. A new
  **collection filter** in the toolbar narrows the list to one folder, and a
  prompt&rsquo;s details show its collection. The collection is a sync-safe field
  (both backends + validation + the sync round-trip) that travels through
  export/import — like `color`, it&rsquo;s metadata, not part of version history.
- **Import from ChatGPT.** Drop (or pick) a ChatGPT **data export**
  (`conversations.json`) and each conversation becomes a prompt — its title plus
  the first user message as the body — tagged `chatgpt` and filed into a
  **ChatGPT** collection so the whole import is easy to find and tidy up. Existing
  JSON / `.md` / `.txt` import is unchanged; duplicate detection still flags
  imports that match prompts you already have.

## [3.5.5] — 2026-08-14

### Added
- **Per-field variable hints.** A `{{placeholder}}` can now carry a short hint
  shown under its field in the fill dialog: `{{topic|what to write about}}`, and
  it combines with a default — `{{tone=formal|how it should read}}`. A `|` starts
  the hint (so a default value stops at the pipe). Plain `{{name}}` is unchanged.
- **Trash auto-purge (desktop).** A new **Settings → This device** option clears
  the *contents* of items deleted longer ago than a chosen window (Off / 7 / 30 /
  90 days) on launch. The deletion tombstone is kept so the delete still syncs —
  only the old content is dropped.
- **Per-device names (desktop).** Name each install in **Settings → This device**,
  and prompts it edits are stamped with that name — a prompt&rsquo;s details show
  **Last edited on <device>**. The stamp travels through sync, so you can tell
  which machine last touched a prompt. Empty name records nothing.
- **One-command server install.** A new `install.sh` stands up the sync server
  from the prebuilt image with a generated token and a persistent volume in one
  line (`curl -fsSL …/install.sh | sh`); re-running updates in place. Plus a
  ready-to-paste **Portainer / Unraid** stack in the self-hosting docs. (The
  daily volume-backup sidecar already ships commented in `docker-compose.yml`.)
- **Templates.** Mark any entry as a **template** (a checkbox in the editor) and
  it becomes a starting point in a new dropdown beside **New Prompt/Snippet**.
  Picking one opens the editor pre-filled with the template's content as a brand
  new entry (its own fresh id) — the new entry isn't itself a template unless you
  say so. Templates carry a badge in the list/detail, and the flag is a sync-safe
  column that travels through export/import and sync.
- **Side-by-side diff in History.** The version diff gains a **Split** view
  (alongside Diff and Full text) that shows the two versions in two columns —
  old on the left, new on the right, edited lines paired on the same row. Works
  with the "vs any version" picker too.
- **Import-time duplicate heads-up.** When importing files, the summary now notes
  how many imported prompts look like duplicates of ones already in your library
  (or of earlier files in the same batch), so you can tidy up via **Insights →
  Possible duplicates**. Non-blocking — everything is still imported.
- **Per-prompt color.** Tag any prompt with a color from a small palette for
  faster visual scanning of the grid/list — the card shows a colored left
  accent. Set it while editing (a swatch row in the form) or change it in a
  click from the detail view's color picker. The color travels with the prompt
  through export/import and sync, and is validated to the fixed palette on every
  write path in both backends; it's visual metadata, so it doesn't add a version
  to a prompt's history.

## [3.4.0] — 2026-08-11

### Added
- **Compare any two prompt versions.** In a prompt's **History**, an expanded
  version can now be diffed not just against the current text but against **any
  other past version** — a small "vs" picker chooses the comparison target, and
  the diff always reads chronologically (older → newer).
- **Bulk tagging.** In selection mode, the action bar now has a **Tag** action:
  type a tag once and it's added to every selected entry (normalized and skipped
  where already present). Completes the multi-select toolkit alongside pin, set
  kind, export, and delete.
- **Background auto-sync (desktop).** When a sync server is connected, **Settings
  → Sync server** now offers an **Auto-sync** interval (off / 5 / 15 / 30 / 60
  min). On top of the existing startup sync and manual **Sync now**, the app will
  reconcile with the server on that timer while it's open — so your machines stay
  in sync hands-free. A tick is skipped if a sync is already running, and failures
  stay quiet (the header indicator reflects them). The preference is per-install.
- **Export the whole library as Markdown.** Alongside the JSON export (which is
  re-importable), **Settings → Library** now has **Export Markdown** — one
  readable `.md` document with every entry under a heading (its language and tags
  as a meta line, prompts as prose and code snippets as fenced blocks), separated
  by rules. Good for reading, sharing, or archiving your prompts outside the app.

## [3.3.0] — 2026-08-11

### Added
- **Duplicate detection.** The **Usage insights** panel now has a **Possible
  duplicates** section that groups entries whose content is effectively identical
  (whitespace-insensitive, so reformatted copies still match). Each group lists
  its copies with their usage count and age — click one to open it and delete the
  ones you don't need. It's a cheap exact match computed over the loaded library,
  so there's nothing to configure and no false-positive fuzzy guessing.
- **Linked prompts (`[[title]]`).** A prompt can reference another by its title —
  write `[[Base system prompt]]` in the body and the detail view gains a **Linked
  prompts** section: **Links to** (each reference, click to open it in place) and
  **Referenced by** (the prompts that point at this one). Unresolved links are
  shown as "not found" rather than breaking. Like `{{variables}}`, links are read
  from the body (nothing to store, and they travel through export/sync), and they
  apply to **prompts only** — a code snippet's `[[ … ]]` stays literal.

## [3.2.0] — 2026-08-11

### Added
- **Typed variables & defaults.** A prompt's `{{placeholders}}` can now declare a
  **type** and a **default value** right in the body — no settings, no new schema.
  `{{tone:select(formal,playful)}}` becomes a dropdown, `{{notes:multiline}}` a
  text area, `{{when:date}}` a date picker, and `{{count:number}}` a number field;
  `{{topic=AI safety}}` (or `{{tone:select(a,b)=a}}`) pre-fills a default in the
  copy dialog. Plain `{{name}}` behaves exactly as before, and an unknown type
  quietly falls back to a text field. Because the definition lives in the prompt
  text, it exports and syncs with the prompt — nothing to migrate.

### Fixed
- **Startup hydration mismatch (syntax-highlight theme).** The highlight
  stylesheet is now selected after mount so the first client render matches the
  statically-exported HTML, instead of resolving straight to the dark stylesheet
  and forcing React to regenerate that part of the page on every load. This also
  clears a follow-on "script tag while rendering" console error that the
  regeneration triggered. Both themes are still preloaded, so there's no visible
  change; it just removes the mismatch and the client re-render.

## [3.1.0] — 2026-08-11

### Added
- **Tray quick-capture (desktop).** SnipVault now lives in the system tray and
  responds to a global hotkey (default **Ctrl/⌘+Shift+V**) that pops up a small,
  always-on-top window from anywhere — no need to switch to the full app. Two
  modes: **Capture** (paste or type a prompt and save it, ⌘/Ctrl+Enter) and
  **Find & copy** (fuzzy-search your library and copy an entry to the clipboard).
  Closing the pop-up just hides it; the tray menu offers Quick capture, Open, and
  Quit. Configure the hotkey or turn the feature off in **Settings → Quick
  capture**. Desktop-only; the web app and sync are unaffected.

## [3.0.1] — 2026-08-11

### Added
- **nginx and Traefik reverse-proxy examples** for terminating HTTPS, alongside
  the existing Caddy option — self-hosters can pick whichever proxy they prefer.
  `docker-compose.yml` now carries commented, ready-to-enable `nginx` and
  `traefik` services (plus `nginx.example.conf`), and `docs/self-hosting.md`
  documents all three. The nginx example raises `client_max_body_size` so large
  sync pushes aren't rejected, and every option forwards `X-Forwarded-For` for
  the auth rate-limiter.

## [3.0.0] — 2026-08-11

Server-focused release: the self-hosted sync server can now host **several users
on one machine**, each with a completely private library, plus a batch of
hardening. **The desktop app is unchanged** — each person just enters their own
token. Single-user servers keep working exactly as before; no data migration and
no sync-protocol change.

### Added
- **Multi-user server.** Set `SNIPVAULT_TOKENS=alice:tokA,bob:tokB` (instead of a
  single `SNIPVAULT_TOKEN`) and each user gets their **own** vault at
  `data/users/<user>/snippets.db`, keyed by their own token. Isolation is
  structural — every request is routed to the caller's own database file, so one
  user physically cannot read or sync another's snippets. If both env vars are
  set, the multi-user list takes precedence. Adding/removing a user is an env
  edit plus a restart.
- **Auth rate limiting.** Repeated failed authentication attempts from one client
  are throttled with a `429` (sliding window, keyed by client IP) to blunt brute
  force on a weak token. Valid clients are never throttled. Tunable via
  `SNIPVAULT_RATELIMIT_MAX` / `SNIPVAULT_RATELIMIT_WINDOW_MS`.
- **Richer `/api/status` endpoint.** A new token-gated, per-user status route
  returns the library size, last-write time, and server version — useful for
  monitoring. `/api/health` stays the minimal liveness probe.
- **HTTPS via Caddy.** A ready-to-enable, commented `caddy` service in
  `docker-compose.yml` plus `Caddyfile.example` terminate TLS with automatic
  Let's Encrypt certificates — recommended once several users share one box.

### Security
- Multi-user token matching scans the whole list in **constant time** (no early
  return), so response timing can't reveal which — or whether any — token
  matched. The user id a request resolves to is derived solely from its token;
  any client-supplied `x-snipvault-user` header is stripped, so it can't be
  spoofed. User ids are strictly validated (`A–Z a–z 0–9 _ -`, 1–64 chars) so
  they can't escape the per-user data directory.

## [2.15.3] — 2026-08-10

### Fixed
- **Settings no longer scrolls the page behind it.** Scrolling to the bottom of
  the Settings dialog used to start scrolling the main window; the background is
  now frozen while Settings is open.
- **Settings now tracks the window size.** The dialog is sized against the live
  window rather than a fixed viewport unit, so it grows and shrinks correctly as
  you resize the app instead of keeping a stale height.

## [2.15.2] — 2026-08-10

### Fixed
- **Settings dialog now scrolls.** On shorter windows the Settings panel could
  overflow the screen with no way to scroll, so its lower controls (and the
  Library import/export/Trash actions) were unreachable without resizing the whole
  app. The dialog is now capped to the viewport height with a scrollable body and
  a pinned header.

## [2.15.1] — 2026-08-10

### Changed
- **Tidier header; utilities moved into Settings.** The header now keeps just the
  essentials (New, Insights, Settings, theme, and the sync indicator). **Import**,
  **Export library**, **Trash**, and the **accent color** picker now live in
  **Settings**, under new **Library** and **Appearance** sections. Settings is now
  available in the **web app** too (its desktop-only sections — sync server,
  database location, backups, updates — stay hidden there). No behavior changes,
  and drag-and-drop import still works.

## [2.15.0] — 2026-08-10

### Added
- **Global tag manager.** A new **Tags** button (next to Views / Sort) opens a
  manager that lists every tag with its usage count and lets you **rename**,
  **merge**, or **delete** a tag across the whole library in one step. Renaming a
  tag to a name another tag already uses merges the two. Changes bump each
  affected entry's `updated_at`, so they sync like any other edit. Works on both
  the desktop and the web/server backends.
- **"Run in…" launcher.** The prompt detail view has a **Run in** menu that
  copies the prompt and opens it in a chat app — **ChatGPT**, **Claude**,
  **Gemini**, or **AI Studio** out of the box, plus any custom targets you add
  (name + URL, remembered locally). For a prompt with `{{variables}}` it opens
  the fill-in dialog first and launches once you copy the completed text. On the
  desktop the link opens in your real browser (never inside the app window).
- **Live placeholder highlight.** In the detail view, a prompt's
  `{{placeholders}}` are now visually highlighted in the Raw view, so it's obvious
  what still needs filling before you copy.

## [2.14.0] — 2026-08-10

### Added
- **Multi-select bulk actions.** A new **Select** toggle (next to Views / Sort)
  turns on selection mode: tick the checkbox on any entries and act on them all
  at once from the bottom action bar — **Pin / Unpin**, set kind to **Prompt** or
  **Code**, **Export** the selection to a single JSON file, or **Delete** (a
  two-step confirm; deleted entries move to Trash and can be restored). **Select
  all** grabs everything currently visible, and **Esc** leaves selection mode.
  Bulk kind changes go through the normal edit path, so each still records a
  version in the entry's history.

## [2.13.0] — 2026-08-10

### Added
- **Markdown preview for prompts.** The detail view now has a **Raw / Preview**
  toggle for prompts: **Preview** renders the body as Markdown — headings, bold
  and italic, inline and fenced code, links, blockquotes, ordered and unordered
  lists, and horizontal rules. Raw stays the default (with its Copy button and
  syntax highlighting), and code snippets are unaffected. The renderer is
  built-in and safe by construction — it parses to a fixed set of elements and
  never injects HTML, and link targets are restricted to `http(s)`/`mailto`, so
  untrusted or imported prompt text can't smuggle in markup or scripts.

## [2.12.0] — 2026-08-10

### Added
- **Export as Markdown (.md).** The detail view now has a **.md** button that
  downloads the prompt as a Markdown file (heading + body, or a fenced code
  block for code snippets) — alongside the existing JSON export.
- **Keyboard navigation.** Use **j / k** (or ↑ / ↓) to move the highlight
  through the grid or list, and **Enter** to open the highlighted entry. (`/`
  still jumps to search, Ctrl/⌘-K opens the command palette.)
- **Hover preview.** In the compact list view, hovering an entry's title shows
  a quick peek — its description and the start of the body — without opening it.

## [2.11.0] — 2026-08-10

### Added
- **Empty Trash & Restore all.** The Trash view now has **Restore all** (brings
  back every deleted prompt at once) and **Empty trash** (permanently clears the
  deleted content). Emptying is sync-safe: it blanks each entry's content but
  keeps the deletion tombstone, so an emptied prompt can't be resurrected by
  another device on the next sync — and the emptied state propagates too.

## [2.10.0] — 2026-08-09

### Added
- **Saved searches (views).** Save the current filter combo — search, language,
  tag, kind, sort, favourites, model — under a name from the new **Views**
  dropdown, then re-apply it in one click. Views are stored locally per install.
- **Accent themes.** A palette button in the header lets you switch the app's
  accent colour (blue, violet, emerald, rose, orange, teal). Your choice is
  remembered and applied instantly, in both light and dark mode.

## [2.9.0] — 2026-08-09

### Added
- **Duplicate a prompt.** A new **Duplicate** action (on each card and in the
  detail view) forks a prompt into a fresh entry titled "… (copy)" — its own
  independent copy to use as a starting point for a variant. It gets a new
  identity and its own history.
- **Usage insights.** A new insights panel (chart icon in the header) summarizes
  your library: total prompts and copies, plus **most used**, **recently used**,
  and **never used** lists — surfacing the copy counts and last-used times the
  app already tracks. Click any entry to open it.
- **Drag-and-drop import.** Drop files anywhere on the window to import them —
  JSON exports merge as before (a whole library merges by id; single/multiple
  prompts are created), and `.md` / `.txt` files each become a new prompt (the
  filename is the title). You can also now select **multiple files** at once in
  the Import picker.
- **Copy as Markdown.** A new action in the detail view copies a prompt as a
  Markdown heading + body, or a code snippet as a language-tagged fenced code
  block — ready to paste into docs, issues, or chat.

## [2.8.0] — 2026-08-09

### Added
- **Diff view in prompt history.** Expanding a past version in the **History**
  section now shows a line-by-line **diff against the current version** (removed
  lines in red, added in green) with a compact `+N −M` summary — so you can see
  exactly what changed before restoring. A **Full text** toggle shows the raw
  version instead.

## [2.7.0] — 2026-08-09

### Added
- **Prompt history (versioning).** Every edit now records the previous version,
  so you can look back and roll forward. The detail view has a new **History**
  section listing past versions with their save time — expand one to preview it,
  or **Restore** to bring it back (restoring is itself an edit, so nothing is
  lost). No-op saves don't add history, and the newest ~50 versions per prompt
  are kept. History is stored locally in each database and is **not synced**, so
  the newest-wins sync model is unchanged.

## [2.6.0] — 2026-08-09

### Added
- **Whole-database backup & restore (desktop).** Settings now has a **Backups
  folder** — a stable, documented location holding timestamped snapshots of your
  entire database, each written with SQLite's online backup API so it's a
  consistent copy even while the app is running (never a torn mid-write file).
  Point an external backup tool (Databasus, restic, Time Machine, a cloud-sync
  folder, cron…) at that folder. **Back up now** writes a snapshot (the newest
  are kept, older ones pruned), **Open folder** reveals it in the file manager,
  and **Restore…** replaces your current library from a chosen backup — the file
  is validated as a SnipVault database first, so an unrelated or corrupt file
  can't clobber your data. An opt-in **"back up on launch"** toggle writes a
  snapshot automatically (at most once a day). The self-hosted **server** can be
  backed up the same way — see `docs/self-hosting.md` ("Backing up the server")
  and the commented **`backup`** sidecar in `docker-compose.yml`.

### Security
- **Sync token moved to the OS credential store.** On the desktop the sync
  server's access token is now kept in the operating system's secure store
  (Windows Credential Manager / macOS Keychain / Linux Secret Service) instead of
  in plaintext in `config.json`, which now holds only the server URL. An existing
  plaintext token is migrated into the secure store automatically on first launch
  and blanked from the file. If no secure store is available (e.g. a headless
  Linux box), the token falls back to `config.json` so sync keeps working.

## [2.5.0] — 2026-08-09

### Added
- **Command palette (Cmd/Ctrl-K).** A quick launcher to fuzzy-search your whole
  library by title, tag, language, or model and copy an entry without opening the
  full view. Selecting a prompt that has `{{variables}}` opens the fill-in dialog
  first, just like copying from a card. (Ctrl/⌘-K now opens the palette; press
  `/` to jump to the search box.)
- **Kind quick-filter.** An **All / Prompts / Code** segmented control with live
  counts, to narrow the grid to one entry type at a glance.
- **Sort options.** Sort the library by **Newest** (default), **Most used**,
  **Recently used**, or **A–Z**. Pinned entries still lead every order. Applied
  identically on the desktop and web/server backends.

### Changed
- **Prompt variables now remember their last-used values.** The fill-in dialog
  pre-fills each `{{variable}}` with what you entered last time for that prompt
  (stored locally per entry), so re-running a prompt is faster.

### Security
- Waived three newly-disclosed **build-time-only** advisories in the CSS
  toolchain (`postcss` and `nanoid`, reachable only via the build-time CSS
  pipeline — never at runtime) so `pnpm audit --prod` passes again. The audit
  now also re-runs when `pnpm-workspace.yaml` (where the waivers live) changes.
  Runtime-reachable dependencies remain un-waived and still fail CI.

## [2.4.0] — 2026-08-09

### Added
- **Trash (recently deleted).** A new Trash button in the header lists entries
  you've deleted and lets you **restore** any of them — deletes were already
  soft (kept as tombstones so they sync), and this surfaces them as a safety
  net. Restoring reuses the same undelete path as undo, so it syncs cleanly
  without creating duplicates.
- **Prompt variables.** Prompts can now contain `{{placeholders}}` (e.g.
  `{{topic}}`, `{{tone}}`). Copying such a prompt opens a small **fill-in dialog**
  — one field per variable with a live preview — and copies the completed text.
  Variable-free prompts copy in one click as before, and code snippets keep their
  literal braces untouched. A badge shows how many variables a prompt has.
- **Whole-library export & smarter import.** A new export button downloads your
  entire library as a single JSON file (`snipvault-library-<date>.json`).
  Importing that file **merges by entry id** — re-importing updates existing
  entries in place (newest edit wins) instead of creating duplicates — while
  importing single/multiple exported prompts works as before. A clean backup and
  transfer story that round-trips losslessly.
- **Sync status indicator.** When a sync server is configured, the header now
  shows a live indicator — a spinner while syncing, the time since the last
  successful sync ("Synced 2m ago", remembered across launches), or a "Sync
  failed" state with the error on hover. Clicking it syncs immediately. Syncs
  started from Settings or first-run setup update the same indicator.
- **Automated test suite + CI.** vitest unit tests for the API validators
  (`lib/api-utils.ts`) and a dependency-free `node:test` HTTP integration suite
  that exercises the sync-server API (auth gate, CRUD, and the newest-wins sync
  merge) against a throwaway database. A new **Tests** GitHub Actions workflow
  runs both on every push and pull request, complementing the Rust tests and the
  security audit. Run locally with `pnpm test`.

### Changed
- The self-hosted server's database location can now be overridden with the
  **`SNIPVAULT_DB_PATH`** environment variable (defaults to `./data/snippets.db`
  as before) — useful for placing the file on a specific volume, and used by the
  test harness to run against a disposable database.

## [2.3.3] — 2026-08-07

### Changed
- **Download/import toasts** are easier to spot and no longer clobber each
  other:
  - They now use a **distinct solid color** (emerald for confirmations, rose for
    errors) instead of blending into the app's card/background.
  - The download confirmation now says **where the file went** — "…to your
    Downloads folder (filename.json)".
  - Toasts **stack up to three** (newest at the bottom); exporting several
    prompts in a row shows each one, and a fourth evicts the oldest.

## [2.3.2] — 2026-08-06

### Changed
- The **download/export confirmation** ("Downloaded prompt/snippet …") now
  appears as a rounded popup **pinned to the bottom-center of the screen**,
  instead of an inline banner at the top of the page. Import confirmations use
  the same bottom popup.
- **Sync server:** the root URL now serves a small **status page** instead of
  the full web UI when a `SNIPVAULT_TOKEN` is set. On a token-protected server
  the browser UI can't authenticate (there's no place to enter the token), so it
  would only render a dead shell; the status page makes the endpoint's purpose
  clear. Servers run without a token (local dev, or an intentionally open web
  app via `SNIPVAULT_ALLOW_NO_AUTH=1`) still serve the full app. Server-only
  change; the desktop app is unaffected.

## [2.3.1] — 2026-07-26

### Changed
- The header's create button now reads **"New Prompt/Snippet"** (was "New
  Prompt"), reflecting that entries can be either.

### Added
- **Download confirmation** when exporting a single prompt/snippet — a short
  toast ("Downloaded prompt/snippet …") now appears so it's clear the file
  saved, instead of exporting silently.

## [2.3.0] — 2026-07-26

### Added
- **Entry kind: prompt vs. code snippet.** Each entry can now be marked as a
  *prompt* or a *code snippet* in the add/edit form. Code snippets show a small
  "Code" badge in the card and detail views.

### Changed
- The approximate **token estimate is now hidden for code snippets** (in the
  form, card, and detail views), where it isn't meaningful. Character and word
  counts still show for both kinds.

### Notes
- `kind` is a new sync-safe column defaulting to `prompt`. Existing entries and
  older sync peers are treated as prompts automatically — no data migration and
  no sync-protocol change. Self-hosted servers can be updated at any time; the
  feature is backward compatible either way.

## [2.2.2] — 2026-07-25

### Security
- Hardened the self-hosted sync server and desktop sync: request size/record
  caps on the sync endpoint, incoming-record sanitization on both ends
  (bounding field sizes and rejecting bogus timestamps that could poison the
  newest-wins merge), and a stricter production token gate.
- Updated the CI security-audit workflow to waive only build-time/transitive
  advisories, keeping runtime dependency checks meaningful.

## [2.2.1] — 2026-07-24

### Fixed
- Desktop sync now works with servers on **non-default ports** (the HTTP
  capability scope previously blocked them).
- Several **self-hosting fixes**: the container no longer crash-loops, starts
  Next.js directly, ships a health check and log-viewer-friendly logging, and
  `docker-compose` defaults to the published GHCR image with clearer token
  guidance.

## [2.2.0] — 2026-07-24

### Added
- **Two-way incremental sync** between the desktop app and a self-hosted server,
  using stable per-record UUIDs and soft-delete tombstones so edits and
  deletions converge across machines (most-recent-edit-wins per record).

## [2.1.0] — 2026-07-23

### Added
- **Self-hosted sync server** and a desktop **remote mode** to reconcile a
  library against it.

## [2.0.2] — 2026-07-10

### Added
- Let users **choose the new database location** during first-run setup.

## [2.0.1] — 2026-07-04

### Fixed
- Fixed 33 audited bugs and hardened runtime parity between the web and desktop
  backends and their error handling.

## [2.0.0] — 2026-07-03

### Added
- **Token counts** and length stats per prompt.
- **Model / target metadata** on entries, with filtering.
- **Favorites filter**, **undo-after-delete**, and **usage tracking**
  (copy counts and last-used time).
- **List and detail views** for browsing the library.

## [1.5.0] — 2026-07-03

### Added
- **Favorites** (pinning), **prompt import**, and **single-prompt export**.

## [1.4.1] — 2026-07-03

### Security
- General security hardening.

## [1.4.0] — 2026-07-02

### Added
- **In-app auto-updater** for the desktop app (signed updates).

## [1.3.0] — 2026-07-02

### Added
- **Copy button**, **keyboard shortcuts**, and **library stats**.

## [1.2.0] — 2026-07-01

### Added
- **First-run database setup** and **database backup** (desktop).

## [1.1.0] — 2026-07-01

### Added
- **Tag autocomplete** with suggestions from existing tags.

## [1.0.0] — 2026-06-14

### Added
- Initial release: a local-first prompt/snippet vault with tags, language and
  syntax highlighting, and search — available as a Tauri desktop app and a
  Next.js web app over a shared SQLite schema.

[Unreleased]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v4.2.1...HEAD
[4.2.1]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v4.2.0...v4.2.1
[4.2.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v4.1.0...v4.2.0
[4.1.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v4.0.2...v4.1.0
[4.0.2]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v4.0.1...v4.0.2
[4.0.1]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v4.0.0...v4.0.1
[4.0.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v3.6.0...v4.0.0
[3.6.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v3.5.5...v3.6.0
[3.5.5]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v3.4.0...v3.5.5
[3.4.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v3.3.0...v3.4.0
[3.3.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v3.2.0...v3.3.0
[3.2.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v3.1.0...v3.2.0
[3.1.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v3.0.1...v3.1.0
[3.0.1]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v3.0.0...v3.0.1
[3.0.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v2.15.3...v3.0.0
[2.15.3]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v2.15.2...v2.15.3
[2.15.2]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v2.15.1...v2.15.2
[2.15.1]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v2.15.0...v2.15.1
[2.15.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v2.14.0...v2.15.0
[2.14.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v2.13.0...v2.14.0
[2.13.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v2.12.0...v2.13.0
[2.12.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v2.11.0...v2.12.0
[2.11.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v2.10.0...v2.11.0
[2.10.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v2.9.0...v2.10.0
[2.9.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v2.8.0...v2.9.0
[2.8.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v2.7.0...v2.8.0
[2.7.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v2.6.0...v2.7.0
[2.6.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v2.5.0...v2.6.0
[2.5.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v2.4.0...v2.5.0
[2.4.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v2.3.3...v2.4.0
[2.3.3]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v2.3.2...v2.3.3
[2.3.2]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v2.3.1...v2.3.2
[2.3.1]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v2.3.0...v2.3.1
[2.3.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v2.2.2...v2.3.0
[2.2.2]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v2.2.1...v2.2.2
[2.2.1]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v2.2.0...v2.2.1
[2.2.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v2.1.0...v2.2.0
[2.1.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v2.0.2...v2.1.0
[2.0.2]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v2.0.1...v2.0.2
[2.0.1]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v2.0.0...v2.0.1
[2.0.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v1.5.0...v2.0.0
[1.5.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v1.4.1...v1.5.0
[1.4.1]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v1.4.0...v1.4.1
[1.4.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v1.3.0...v1.4.0
[1.3.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v1.2.0...v1.3.0
[1.2.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v1.1.0...v1.2.0
[1.1.0]: https://github.com/FranciszekRyszka/Snippet-Vault/compare/v1.0.0...v1.1.0
[1.0.0]: https://github.com/FranciszekRyszka/Snippet-Vault/releases/tag/v1.0.0
