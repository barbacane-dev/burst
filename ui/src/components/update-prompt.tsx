import { useState, useSyncExternalStore } from "react";
import { applyUpdate, subscribeToUpdate, updateAvailable } from "../lib/service-worker";

/** Offers the new build of the client once the browser has installed it. */
export function UpdatePrompt() {
  const available = useSyncExternalStore(subscribeToUpdate, updateAvailable);
  const [dismissed, setDismissed] = useState(false);
  if (!available || dismissed) return null;

  return (
    <div
      role="status"
      className="fixed left-1/2 top-3 z-50 flex -translate-x-1/2 items-center gap-3 rounded-lg bg-gray-900 px-4 py-2 text-sm text-white shadow-lg dark:bg-gray-800"
    >
      <span>A new version of Burst is available.</span>
      <button
        type="button"
        onClick={applyUpdate}
        className="rounded-md bg-indigo-600 px-3 py-1 font-medium hover:bg-indigo-500"
      >
        Reload
      </button>
      <button
        type="button"
        onClick={() => setDismissed(true)}
        className="rounded-md px-2 py-1 text-gray-300 hover:text-white"
      >
        Later
      </button>
    </div>
  );
}
