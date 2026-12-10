import { describe, expect, it } from "vitest";
import {
  hasJsonBodyOrNone,
  isAllowedHost,
  isAllowedOrigin,
  isStrongToken,
  isUnsafeMethod,
  parseAllowedHosts,
  rateLimitKey,
} from "./request-guard";

describe("rateLimitKey", () => {
  it("ignores a client-supplied X-Forwarded-For without a trusted proxy", () => {
    expect(rateLimitKey("10.0.0.7", false)).toBe("global");
    expect(rateLimitKey("1.2.3.4, 10.0.0.7", false)).toBe("global");
  });
  it("uses the rightmost hop behind a trusted proxy", () => {
    expect(rateLimitKey("6.6.6.6, 203.0.113.9", true)).toBe("203.0.113.9");
  });
  it("falls back to the global bucket when the header is missing or empty", () => {
    expect(rateLimitKey(null, true)).toBe("global");
    expect(rateLimitKey(" , ", true)).toBe("global");
  });
});

describe("isStrongToken", () => {
  it("requires at least 32 characters", () => {
    expect(isStrongToken("a".repeat(31))).toBe(false);
    expect(isStrongToken("a".repeat(32))).toBe(true);
  });
});

describe("isAllowedHost", () => {
  const allowed = parseAllowedHosts("NAS.lan, vault.example.com:8443");
  it("accepts localhost and IP literals, with or without a port", () => {
    for (const h of ["localhost:3000", "127.0.0.1", "192.168.1.20:3000", "[::1]:3000", "[fe80::1]"]) {
      expect(isAllowedHost(h, [])).toBe(true);
    }
  });
  it("accepts operator-listed names case-insensitively", () => {
    expect(isAllowedHost("nas.lan:3000", allowed)).toBe(true);
    expect(isAllowedHost("Vault.Example.com", allowed)).toBe(true);
  });
  it("rejects other names (DNS rebinding) and malformed values", () => {
    expect(isAllowedHost("attacker.example:3000", allowed)).toBe(false);
    expect(isAllowedHost("localhost.attacker.example", [])).toBe(false);
    expect(isAllowedHost("999.1.1.1", [])).toBe(false);
    expect(isAllowedHost(null, [])).toBe(false);
    expect(isAllowedHost("", [])).toBe(false);
  });
});

describe("isAllowedOrigin", () => {
  it("allows requests without Origin (non-browser clients)", () => {
    expect(isAllowedOrigin(null, "localhost:3000")).toBe(true);
  });
  it("allows the server's own origin and the desktop app", () => {
    expect(isAllowedOrigin("http://localhost:3000", "localhost:3000")).toBe(true);
    expect(isAllowedOrigin("tauri://localhost", "192.168.1.5:3000")).toBe(true);
    expect(isAllowedOrigin("http://tauri.localhost", "192.168.1.5:3000")).toBe(true);
  });
  it("refuses cross-site and opaque origins", () => {
    expect(isAllowedOrigin("https://evil.example", "localhost:3000")).toBe(false);
    expect(isAllowedOrigin("http://localhost:4000", "localhost:3000")).toBe(false);
    expect(isAllowedOrigin("null", "localhost:3000")).toBe(false);
  });
});

describe("isUnsafeMethod", () => {
  it("treats only GET/HEAD/OPTIONS as safe", () => {
    expect(isUnsafeMethod("get")).toBe(false);
    expect(isUnsafeMethod("HEAD")).toBe(false);
    expect(isUnsafeMethod("POST")).toBe(true);
    expect(isUnsafeMethod("DELETE")).toBe(true);
  });
});

describe("hasJsonBodyOrNone", () => {
  it("accepts bodiless requests regardless of type", () => {
    expect(hasJsonBodyOrNone(null, null, null)).toBe(true);
    expect(hasJsonBodyOrNone("text/plain", "0", null)).toBe(true);
  });
  it("accepts JSON bodies, with parameters", () => {
    expect(hasJsonBodyOrNone("application/json", "12", null)).toBe(true);
    expect(hasJsonBodyOrNone("Application/JSON; charset=utf-8", null, "chunked")).toBe(true);
  });
  it("rejects form and text bodies (what a cross-site form can send)", () => {
    expect(hasJsonBodyOrNone("text/plain", "12", null)).toBe(false);
    expect(hasJsonBodyOrNone("application/x-www-form-urlencoded", "5", null)).toBe(false);
    expect(hasJsonBodyOrNone(null, "5", null)).toBe(false);
  });
});
