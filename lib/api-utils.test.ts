import { describe, it, expect } from "vitest";
import {
  escapeLike,
  sanitizeTags,
  sanitizeModel,
  sanitizeKind,
  parseId,
  validTimestampOr,
  ftsMatchQuery,
  clampFutureTimestamp,
  formatDbTimestamp,
  readJsonBody,
  snippetFieldsError,
  MAX_CLOCK_SKEW_MS,
  MAX_CODE_LEN,
} from "./api-utils";

// These pure helpers guard every web write path and mirror the desktop's
// src-tauri/src/validation.rs. They're the highest-value unit tests: fast, no
// server or database, and they pin down the exact normalization rules.

describe("sanitizeKind", () => {
  it("keeps 'code', defaults everything else to 'prompt'", () => {
    expect(sanitizeKind("code")).toBe("code");
    expect(sanitizeKind(" code ")).toBe("code"); // trimmed
    expect(sanitizeKind("prompt")).toBe("prompt");
    expect(sanitizeKind("nonsense")).toBe("prompt");
    expect(sanitizeKind(undefined)).toBe("prompt");
    expect(sanitizeKind(42)).toBe("prompt");
  });
});

describe("sanitizeTags", () => {
  it("lowercases, trims, drops empties, dedupes", () => {
    expect(sanitizeTags(["  A ", "a", "b", ""])).toEqual(["a", "b"]);
  });
  it("ignores non-arrays and non-string items", () => {
    expect(sanitizeTags("nope")).toEqual([]);
    expect(sanitizeTags([1, null, "ok"])).toEqual(["ok"]);
  });
  it("caps at 20 tags", () => {
    const many = Array.from({ length: 30 }, (_, i) => `t${i}`);
    expect(sanitizeTags(many)).toHaveLength(20);
  });
});

describe("sanitizeModel", () => {
  it("trims and caps at 100 chars; non-strings become ''", () => {
    expect(sanitizeModel("  gpt-4o  ")).toBe("gpt-4o");
    expect(sanitizeModel(123)).toBe("");
    expect(sanitizeModel("x".repeat(200))).toHaveLength(100);
  });
});

describe("parseId", () => {
  it("accepts only plain non-negative integers", () => {
    expect(parseId("7")).toBe(7);
    expect(parseId("0")).toBe(0);
    expect(parseId("7abc")).toBeNull();
    expect(parseId("1e2")).toBeNull();
    expect(parseId("-3")).toBeNull();
    expect(parseId("")).toBeNull();
  });
});

describe("validTimestampOr", () => {
  it("accepts a stored-format timestamp", () => {
    expect(validTimestampOr("2026-08-04 10:00:00", null)).toBe(
      "2026-08-04 10:00:00"
    );
  });
  it("falls back for bad shapes or bogus dates", () => {
    expect(validTimestampOr("not-a-date", null)).toBeNull();
    expect(validTimestampOr("2026-08-04T10:00:00", "fb")).toBe("fb"); // wrong separator
    expect(validTimestampOr(12345, null)).toBeNull();
  });
});

describe("ftsMatchQuery", () => {
  it("quotes each token as a prefix term, AND-ed", () => {
    expect(ftsMatchQuery("lazy dog")).toBe('"lazy"* "dog"*');
  });
  it("splits on punctuation and drops empties", () => {
    expect(ftsMatchQuery("foo-bar, baz")).toBe('"foo"* "bar"* "baz"*');
  });
  it("keeps unicode letters/numbers as single tokens", () => {
    expect(ftsMatchQuery("Übersetzung 2024")).toBe('"Übersetzung"* "2024"*');
  });
  it("returns null when there are no searchable tokens", () => {
    expect(ftsMatchQuery("%")).toBeNull();
    expect(ftsMatchQuery("   ")).toBeNull();
    expect(ftsMatchQuery("!!! ??? ...")).toBeNull();
  });
  it("turns an injection-y string into plain tokens", () => {
    expect(ftsMatchQuery('" OR 1=1 --')).toBe('"OR"* "1"* "1"*');
  });
  it("neutralizes FTS syntax characters (no quotes/stars/colons leak)", () => {
    const q = ftsMatchQuery('near("a" b):c*');
    // Every term is wrapped; no bare FTS operator survives.
    expect(q).toBe('"near"* "a"* "b"* "c"*');
  });
});

describe("escapeLike", () => {
  it("escapes LIKE wildcards so input matches literally", () => {
    expect(escapeLike("100%")).toBe("100\\%");
    expect(escapeLike("a_b")).toBe("a\\_b");
    expect(escapeLike("c\\d")).toBe("c\\\\d");
  });
});

describe("snippetFieldsError", () => {
  const langs = new Set(["text", "python"]);
  const ok = { title: "t", code: "c", language: "text", description: undefined };
  it("accepts a valid snippet", () => {
    expect(snippetFieldsError(ok, langs)).toBeNull();
  });
  it("rejects missing or non-string core fields", () => {
    expect(snippetFieldsError({ ...ok, title: "" }, langs)).toMatch(/required/);
    expect(snippetFieldsError({ ...ok, title: { a: 1 } }, langs)).toMatch(/required/);
    expect(snippetFieldsError({ ...ok, code: ["x"] }, langs)).toMatch(/required/);
    expect(snippetFieldsError({ ...ok, language: undefined }, langs)).toMatch(/required/);
  });
  it("enforces length caps and types", () => {
    expect(snippetFieldsError({ ...ok, title: "x".repeat(256) }, langs)).toMatch(/Title/);
    expect(snippetFieldsError({ ...ok, code: "x".repeat(MAX_CODE_LEN + 1) }, langs)).toMatch(/Content/);
    expect(snippetFieldsError({ ...ok, description: 5 }, langs)).toMatch(/Description/);
    expect(snippetFieldsError({ ...ok, language: "cobol" }, langs)).toBe("Invalid language");
  });
});

describe("clampFutureTimestamp", () => {
  const now = Date.parse("2026-12-10T12:00:00Z");
  it("leaves past and near-future stamps alone", () => {
    expect(clampFutureTimestamp("2020-01-01 00:00:00", now)).toBe("2020-01-01 00:00:00");
    expect(clampFutureTimestamp("2026-12-10 18:00:00", now)).toBe("2026-12-10 18:00:00");
  });
  it("clamps stamps beyond the skew allowance to now", () => {
    expect(clampFutureTimestamp("9999-12-31 23:59:59", now)).toBe("2026-12-10 12:00:00");
    const justOver = formatDbTimestamp(now + MAX_CLOCK_SKEW_MS + 1000);
    expect(clampFutureTimestamp(justOver, now)).toBe("2026-12-10 12:00:00");
  });
});

describe("readJsonBody", () => {
  const req = (body: string, headers: Record<string, string> = {}) =>
    new Request("http://x/api", { method: "POST", body, headers });
  it("parses a body within the cap", async () => {
    expect(await readJsonBody(req('{"a":1}'), 100)).toEqual({ ok: true, body: { a: 1 } });
  });
  it("rejects an oversized body even when Content-Length lies", async () => {
    const big = JSON.stringify({ a: "x".repeat(200) });
    expect((await readJsonBody(req(big), 100)).ok).toBe(false);
    expect(await readJsonBody(req(big, { "content-length": "5" }), 100)).toMatchObject({ status: 413 });
  });
  it("reports invalid JSON as 400", async () => {
    expect(await readJsonBody(req("{nope"), 100)).toMatchObject({ ok: false, status: 400 });
  });
});
