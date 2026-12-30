import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ApiError } from "../lib/api/client";
import { getPushKey, listPushDevices, removePushDevice, type PushDevice } from "../lib/api/push";
import { disablePush, enablePush, pushAvailability, storedSubscriptionId } from "../lib/push";
import { Button } from "./ui/button";

const NOTES: Record<Exclude<ReturnType<typeof pushAvailability>, "available">, string> = {
  "install-first":
    "On iPhone and iPad, add Burst to your Home Screen first: tap Share, then Add to Home Screen, and open Burst from there.",
  blocked: "Notifications are blocked for this site. Allow them in your browser's site settings to turn them on here.",
  unsupported: "This browser cannot receive push notifications.",
};

function failure(err: unknown): string {
  if (err instanceof DOMException && err.name === "NotAllowedError") return "Notifications were not allowed.";
  if (err instanceof ApiError) return err.problem.detail ?? err.problem.title;
  return "Push notifications could not be turned on.";
}

/**
 * Push notifications on this device, and the member's devices that receive
 * them. Nothing shows when the instance has web push off.
 */
export function PushSettings() {
  const queryClient = useQueryClient();
  const availability = pushAvailability();
  const [thisDevice, setThisDevice] = useState(storedSubscriptionId);
  const [error, setError] = useState<string | null>(null);

  const key = useQuery({ queryKey: ["push", "key"], queryFn: getPushKey, retry: false, staleTime: Infinity });
  const devices = useQuery({ queryKey: ["push", "devices"], queryFn: listPushDevices, enabled: key.isSuccess });
  // Fetched before the click, which must reach the browser's permission
  // prompt with nothing to wait for.
  const registration = useQuery({
    queryKey: ["push", "registration"],
    queryFn: async () => (await navigator.serviceWorker.getRegistration()) ?? null,
    enabled: availability === "available",
    staleTime: Infinity,
  });

  const refresh = () => queryClient.invalidateQueries({ queryKey: ["push", "devices"] });
  const enable = useMutation({
    mutationFn: () => enablePush(registration.data!, key.data!),
    onMutate: () => setError(null),
    onSuccess: (id) => {
      setThisDevice(id);
      void refresh();
    },
    onError: (err) => setError(failure(err)),
  });
  const remove = useMutation({
    mutationFn: (id: string) =>
      id === thisDevice ? disablePush(registration.data ?? undefined) : removePushDevice(id),
    onSuccess: (_, id) => {
      if (id === thisDevice) setThisDevice(null);
      void refresh();
    },
  });

  if (!key.isSuccess) return null;
  const list = devices.data ?? [];
  const subscribed = thisDevice !== null && list.some((d) => d.id === thisDevice);

  return (
    <div className="mt-6 border-t border-gray-200 pt-6 dark:border-gray-700">
      <div className="flex items-center justify-between gap-4">
        <div>
          <p className="text-sm font-medium text-gray-900 dark:text-gray-100">Push notifications on this device</p>
          <p className="text-xs text-gray-500 dark:text-gray-400">
            Get notified with no Burst window open. Not sent while you are using Burst elsewhere.
          </p>
        </div>
        {availability === "available" &&
          (subscribed ? (
            <Button variant="secondary" onClick={() => remove.mutate(thisDevice!)} disabled={remove.isPending}>
              Turn off
            </Button>
          ) : (
            <Button
              variant="secondary"
              onClick={() => enable.mutate()}
              disabled={enable.isPending || !registration.data}
            >
              {enable.isPending ? "Turning on..." : "Turn on"}
            </Button>
          ))}
      </div>
      {availability !== "available" && (
        <p role="note" className="mt-3 text-sm text-gray-600 dark:text-gray-300">
          {NOTES[availability]}
        </p>
      )}
      {error && (
        <p role="alert" className="mt-3 text-sm text-red-600 dark:text-red-400">
          {error}
        </p>
      )}
      {list.length > 0 && (
        <div className="mt-4">
          <p className="mb-2 text-xs font-medium uppercase tracking-wide text-gray-500 dark:text-gray-400">
            Devices that receive push notifications
          </p>
          <ul className="divide-y divide-gray-100 dark:divide-gray-800">
            {list.map((device: PushDevice) => (
              <li key={device.id} className="flex items-center justify-between py-2">
                <span className="text-sm text-gray-900 dark:text-gray-100">
                  {device.device}
                  {device.id === thisDevice && (
                    <span className="ml-2 rounded-full bg-indigo-100 px-2 py-0.5 text-xs text-indigo-700 dark:bg-indigo-900/40 dark:text-indigo-300">
                      This device
                    </span>
                  )}
                  <span className="ml-2 text-xs text-gray-500 dark:text-gray-400">
                    added {new Date(device.createdAt).toLocaleDateString()}
                  </span>
                </span>
                <Button
                  variant="ghost"
                  size="sm"
                  aria-label={`Remove ${device.device}`}
                  onClick={() => remove.mutate(device.id)}
                  disabled={remove.isPending}
                >
                  Remove
                </Button>
              </li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}
