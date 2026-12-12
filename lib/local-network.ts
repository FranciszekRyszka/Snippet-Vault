// macOS's Local Network privacy control blocks the app's connection to a sync
// server on the LAN. Rust reports it as "No route to host (os error 65)" and,
// on macOS only, adds a "macOS is blocking SnipVault from your local network"
// hint to the message. Both must be present, so other platforms (where error 65
// can't come from this control) never offer the settings button.
export function isLocalNetworkBlocked(message: string | null | undefined): boolean {
  if (!message) return false;
  return (
    message.includes("os error 65") &&
    message.includes("macOS is blocking SnipVault from your local network")
  );
}
