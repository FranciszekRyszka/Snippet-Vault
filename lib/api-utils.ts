// Shared validation/normalization helpers for the web API routes, so every
// write path (create, update, restore) enforces the same rules and matches the
// desktop backend (src-tauri/src/validation.rs).

// Resource ceilings shared by every write path. App Router route handlers have
// no built-in body-size limit, so each route reads its body through
// readJsonBody. The limits sit far above any realistic prompt or library.
export const MAX_BODY_BYTES = 25 * 1024 * 1024; // whole-request cap (sync push)
export const MAX_SNIPPET_BODY_BYTES = 2 * 1024 * 1024; // single-snippet writes
export const MAX_TITLE_LEN = 255;
export const MAX_CODE_LEN = 500_000;
export const MAX_DESC_LEN = 100_000;
export const MAX_UUID_LEN = 128;
export const MAX_LANGUAGE_LEN = 64;

// How far into the future a client-supplied timestamp may sit (clock skew
// between devices). Anything later is clamped to "now", so a bogus far-future
// `updated_at` can't pin a record forever under newest-wins sync.
export const MAX_CLOCK_SKEW_MS = 24 * 60 * 60 * 1000;

export type JsonBodyResult =
  | { ok: true; body: unknown }
  | { ok: false; status: 400 | 413; error: string };

// Read and parse a JSON request body with a size cap. Checks the declared
// Content-Length first (fast early-out), then the actual bytes, since a client
// can lie about or omit the header.
export async function readJsonBody(
  request: Request,
  maxBytes: number
): Promise<JsonBodyResult> {
  const declared = Number(request.headers.get("content-length"));
  if (Number.isFinite(declared) && declared > maxBytes) {
    return { ok: false, status: 413, error: "Payload too large" };
  }
  const raw = await request.text();
  if (Buffer.byteLength(raw, "utf8") > maxBytes) {
    return { ok: false, status: 413, error: "Payload too large" };
  }
  try {
    return { ok: true, body: JSON.parse(raw) };
  } catch {
    return { ok: false, status: 400, error: "Invalid JSON body" };
  }
}

// Validate the core fields of a snippet write (create/update/restore). Returns
// an error message, or null when the fields are usable as-is.
export function snippetFieldsError(
  fields: { title: unknown; code: unknown; language: unknown; description: unknown },
  validLanguages: ReadonlySet<string>
): string | null {
  const { title, code, language, description } = fields;
  if (typeof title !== "string" || !title || typeof code !== "string" || !code || !language) {
    return "Title, code, and language are required";
  }
  if (title.length > MAX_TITLE_LEN) {
    return `Title must be ${MAX_TITLE_LEN} characters or fewer`;
  }
  if (code.length > MAX_CODE_LEN) {
    return `Content must be ${MAX_CODE_LEN} characters or fewer`;
  }
  if (description !== undefined && description !== null && typeof description !== "string") {
    return "Description must be a string";
  }
  if (typeof description === "string" && description.length > MAX_DESC_LEN) {
    return `Description must be ${MAX_DESC_LEN} characters or fewer`;
  }
  if (typeof language !== "string" || !validLanguages.has(language)) {
    return "Invalid language";
  }
  return null;
}

// "YYYY-MM-DD HH:MM:SS" (UTC) for a millisecond timestamp — the stored format.
export function formatDbTimestamp(ms: number): string {
  return new Date(ms).toISOString().slice(0, 19).replace("T", " ");
}

// Clamp a stored-format timestamp that lies more than MAX_CLOCK_SKEW_MS in the
// future to `now`. Past and near-future values pass through unchanged.
export function clampFutureTimestamp(value: string, nowMs: number = Date.now()): string {
  const parsed = Date.parse(value.replace(" ", "T") + "Z");
  if (Number.isNaN(parsed) || parsed <= nowMs + MAX_CLOCK_SKEW_MS) return value;
  return formatDbTimestamp(nowMs);
}

// Escape LIKE metacharacters so user input matches literally. Pair with an
// `ESCAPE '\'` clause. Without this, a value containing `%` or `_` acts as a
// wildcard (e.g. searching "100%" or a tag of "%" would match everything).
export function escapeLike(s: string): string {
  return s.replace(/\\/g, "\\\\").replace(/%/g, "\\%").replace(/_/g, "\\_");
}

// Normalize a tags payload: coerce to strings, trim, lowercase, drop empties,
// dedupe, cap at 20. Non-string items are ignored rather than throwing.
export function sanitizeTags(tags: unknown): string[] {
  if (!Array.isArray(tags)) return [];
  const seen = new Set<string>();
  for (const t of tags) {
    if (typeof t !== "string") continue;
    const cleaned = t.trim().toLowerCase();
    if (cleaned) seen.add(cleaned);
  }
  return Array.from(seen).slice(0, 20);
}

export function sanitizeModel(model: unknown): string {
  return typeof model === "string" ? model.trim().slice(0, 100) : "";
}

// Bound a device name (the `last_device` stamp) to a trimmed, length-capped
// string. Mirrors the desktop's MAX_DEVICE_LEN so both sides agree.
export function sanitizeDevice(device: unknown): string {
  return typeof device === "string" ? device.trim().slice(0, 64) : "";
}

// Coerce an entry kind to the allowed set. Anything that isn't exactly "code"
// (missing, unknown, non-string) becomes "prompt" — the safe default for a
// prompt vault. Mirrors the desktop's normalize_kind; never throws.
export function sanitizeKind(kind: unknown): "prompt" | "code" {
  return typeof kind === "string" && kind.trim() === "code" ? "code" : "prompt";
}

// The per-prompt color palette (see lib/prompt-colors.ts). Kept as a literal
// here so this module has no client-code dependency; the two lists must match.
const VALID_COLORS = new Set([
  "red",
  "orange",
  "amber",
  "green",
  "teal",
  "blue",
  "violet",
  "pink",
]);

// Coerce a color to the allowed palette. Anything outside it (missing, unknown,
// non-string) becomes "" — no color. Mirrors the desktop's normalize_color.
export function sanitizeColor(color: unknown): string {
  return typeof color === "string" && VALID_COLORS.has(color.trim())
    ? color.trim()
    : "";
}

// Normalize a collection (folder) label: coerce to a string, trim, cap length.
// A free-form single label ("" = none). Mirrors the desktop's normalize_collection.
export function sanitizeCollection(collection: unknown): string {
  return typeof collection === "string" ? collection.trim().slice(0, 100) : "";
}

// Normalize a per-prompt icon (an emoji): coerce to a string, trim, cap length.
// An emoji can be several code units (ZWJ/modifier sequences), so allow a small
// handful of chars. Mirrors the desktop's normalize_icon.
export function sanitizeIcon(icon: unknown): string {
  return typeof icon === "string" ? icon.trim().slice(0, 16) : "";
}

// Build a safe FTS5 MATCH query from raw user input. Splits on non-alphanumeric
// runs into tokens, then quotes each as a prefix term (`"tok"*`) joined by spaces
// (implicit AND). Quoting + the alphanumeric-only split means no FTS5 query-syntax
// character can reach the parser, so a hostile string can't cause a syntax error
// or change the query shape. Returns null when there are no searchable tokens, so
// the caller can treat a non-empty search with no tokens as "matches nothing".
// Mirrors the desktop `fts_match_query` in src-tauri/src/db.rs.
export function ftsMatchQuery(s: string): string | null {
  const terms = s
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean)
    .map((t) => `"${t}"*`);
  return terms.length ? terms.join(" ") : null;
}

// Parse a route `id` segment as a non-negative integer, or return null. Guards
// against parseInt's lax coercion, where "1e2" -> 1 and "7abc" -> 7 would
// otherwise target the wrong row.
export function parseId(id: string): number | null {
  return /^\d+$/.test(id) ? Number(id) : null;
}

// Accept only a stored-format timestamp ("YYYY-MM-DD HH:MM:SS"); otherwise
// return `fallback`, so a bogus value can't pin a row to the top of the sort.
export function validTimestampOr(
  value: unknown,
  fallback: string | null
): string | null {
  if (
    typeof value === "string" &&
    /^\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}$/.test(value) &&
    !Number.isNaN(Date.parse(value.replace(" ", "T")))
  ) {
    return value;
  }
  return fallback;
}
