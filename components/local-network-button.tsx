"use client";

import { useState } from "react";
import { Settings2 } from "lucide-react";
import { openLocalNetworkSettings } from "@/lib/tauri-api";
import { isLocalNetworkBlocked } from "@/lib/local-network";

// Shown under a sync error when macOS's Local Network privacy control is what
// blocked the connection: one click opens the right System Settings pane.
export function LocalNetworkButton({ error }: { error: string | null }) {
  const [failed, setFailed] = useState(false);
  if (!isLocalNetworkBlocked(error)) return null;

  const open = async () => {
    setFailed(false);
    try {
      await openLocalNetworkSettings();
    } catch {
      setFailed(true);
    }
  };

  return (
    <div className="mt-2 flex flex-wrap items-center gap-2">
      <button
        type="button"
        onClick={open}
        className="inline-flex items-center gap-1.5 rounded-md border border-border bg-background px-2.5 py-1.5 text-xs font-medium text-foreground hover:bg-accent"
      >
        <Settings2 className="h-3.5 w-3.5" />
        Open Local Network settings
      </button>
      {failed && (
        <span className="text-xs text-muted-foreground">
          Couldn&apos;t open System Settings. Open it from the Apple menu instead.
        </span>
      )}
    </div>
  );
}
