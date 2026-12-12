import { describe, it, expect } from "vitest";
import { isLocalNetworkBlocked } from "./local-network";

const HINT =
  "macOS is blocking SnipVault from your local network. Open System Settings → Privacy & Security → Local Network, switch SnipVault off and on again, then restart SnipVault and retry.";

describe("isLocalNetworkBlocked", () => {
  it("detects the macOS Local Network denial", () => {
    const msg = `Couldn't reach the sync server. ${HINT} (TCP 192.168.1.20:443: No route to host (os error 65))`;
    expect(isLocalNetworkBlocked(msg)).toBe(true);
  });

  it("ignores error 65 without the macOS hint (other platforms)", () => {
    expect(
      isLocalNetworkBlocked("Couldn't reach the sync server. (TCP 10.0.0.2:80: No route to host (os error 65))")
    ).toBe(false);
  });

  it("ignores other failures and empty values", () => {
    expect(isLocalNetworkBlocked("Couldn't reach the sync server. (DNS: no such host)")).toBe(false);
    expect(isLocalNetworkBlocked("")).toBe(false);
    expect(isLocalNetworkBlocked(null)).toBe(false);
    expect(isLocalNetworkBlocked(undefined)).toBe(false);
  });
});
