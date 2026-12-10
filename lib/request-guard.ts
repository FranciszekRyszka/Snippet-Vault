// Pure request-guard helpers used by proxy.ts. Kept free of Next.js imports so
// they can be unit-tested directly.

// Tokens at least this long are treated as strong: guessing one is infeasible
// even without rate limiting, so a request carrying a valid strong token is never
// throttled (an attacker can't lock a legitimate client out). Shorter tokens are
// still accepted for backwards compatibility, but they stay behind the limiter
// and the server warns about them at startup.
export const MIN_STRONG_TOKEN_LEN = 32;

export function isStrongToken(token: string): boolean {
  return token.length >= MIN_STRONG_TOKEN_LEN;
}

// The rate-limit bucket for a request.
//
// Next.js fills in `x-forwarded-for` from the socket only when the client did
// NOT send one (`??=`), so without a trusted reverse proxy the header is entirely
// client-controlled: keying on it would let an attacker take a fresh bucket per
// guess, or pick a victim's address to lock them out. It is therefore used only
// when the operator declares a proxy that overwrites/appends it
// (SNIPVAULT_TRUST_PROXY=1); the rightmost hop is the one that proxy saw.
// Otherwise every caller shares one global bucket, which bounds the total guess
// rate and can't be dodged.
export function rateLimitKey(
  forwardedFor: string | null,
  trustProxy: boolean
): string {
  if (trustProxy && forwardedFor) {
    const last = forwardedFor.split(",").pop()?.trim();
    if (last) return last;
  }
  return "global";
}

// Parse a comma-separated host allowlist (SNIPVAULT_ALLOWED_HOSTS) into
// lowercase hostnames without ports.
export function parseAllowedHosts(raw: string | undefined): string[] {
  if (!raw) return [];
  return raw
    .split(",")
    .map((h) => stripPort(h.trim().toLowerCase()))
    .filter(Boolean);
}

// Strip an optional :port from a Host value, keeping IPv6 brackets intact.
function stripPort(host: string): string {
  if (host.startsWith("[")) {
    const end = host.indexOf("]");
    return end === -1 ? host : host.slice(0, end + 1);
  }
  const colon = host.lastIndexOf(":");
  return colon === -1 ? host : host.slice(0, colon);
}

const IPV4_RE = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/;

function isIpLiteral(hostname: string): boolean {
  if (hostname.startsWith("[") && hostname.endsWith("]")) return true;
  const m = hostname.match(IPV4_RE);
  return !!m && m.slice(1).every((o) => Number(o) <= 255);
}

// DNS-rebinding guard for an unauthenticated server. A rebinding attack makes
// the victim's browser send requests carrying the attacker's own domain in the
// Host header, so only hosts that can't be rebound are accepted: `localhost`,
// IP literals (what you type to reach a LAN box), and names the operator lists
// in SNIPVAULT_ALLOWED_HOSTS.
export function isAllowedHost(host: string | null, allowed: string[]): boolean {
  if (!host) return false;
  const hostname = stripPort(host.trim().toLowerCase());
  if (!hostname) return false;
  if (hostname === "localhost" || isIpLiteral(hostname)) return true;
  return allowed.includes(hostname);
}

// Origins the desktop app's webview uses (Tauri v2 on each platform). A web page
// can't forge these.
const TAURI_ORIGINS = new Set([
  "tauri://localhost",
  "http://tauri.localhost",
  "https://tauri.localhost",
]);

// CSRF guard for an unauthenticated server: a state-changing request from a
// browser always carries Origin, so it must be this server's own origin (the
// bundled web UI) or the desktop app. A missing Origin means a non-browser
// client (curl, a script), which a cross-site page can't impersonate.
export function isAllowedOrigin(origin: string | null, host: string | null): boolean {
  if (origin === null) return true;
  if (TAURI_ORIGINS.has(origin)) return true;
  if (!host) return false;
  try {
    return new URL(origin).host.toLowerCase() === host.trim().toLowerCase();
  } catch {
    return false; // includes the opaque "null" origin
  }
}

export function isUnsafeMethod(method: string): boolean {
  return !["GET", "HEAD", "OPTIONS"].includes(method.toUpperCase());
}

// A state-changing request that carries a body must declare it as JSON. Every
// route parses JSON, and requiring the type forces a CORS preflight on any
// cross-site attempt (an HTML form can only send form/text types).
export function hasJsonBodyOrNone(
  contentType: string | null,
  contentLength: string | null,
  transferEncoding: string | null
): boolean {
  const hasBody =
    (contentLength !== null && contentLength.trim() !== "0") ||
    transferEncoding !== null;
  if (!hasBody) return true;
  const mime = (contentType ?? "").split(";")[0].trim().toLowerCase();
  return mime === "application/json";
}
