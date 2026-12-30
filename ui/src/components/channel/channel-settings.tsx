import { useState, type FormEvent } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { X } from "lucide-react";
import { setChannelNotify, updateChannel } from "../../lib/api/channels";
import type { Channel, NotifyPreference } from "../../lib/api/types";
import { Button } from "../ui/button";
import { Input } from "../ui/input";

const PREFERENCES: { value: NotifyPreference; label: string; hint: string }[] = [
  { value: "all", label: "All new messages", hint: "Every message, mentions included" },
  { value: "mentions", label: "Mentions only", hint: "When someone mentions you, @channel, or @here while you are online" },
  { value: "nothing", label: "Nothing", hint: "No notifications, mentions included" },
];

/**
 * A channel's settings: what the reader hears about in it, and, for those who
 * may edit it, its name and topic.
 */
export function ChannelSettingsDialog({
  channel,
  canEdit,
  onClose,
}: {
  channel: Channel;
  canEdit: boolean;
  onClose: () => void;
}) {
  const queryClient = useQueryClient();
  const [notify, setNotify] = useState<NotifyPreference>(channel.notify ?? "all");
  const [name, setName] = useState(channel.name ?? "");
  const [topic, setTopic] = useState(channel.topic ?? "");
  const [saved, setSaved] = useState(false);
  const named = channel.kind === "public" || channel.kind === "private";

  const refresh = () => {
    queryClient.invalidateQueries({ queryKey: ["channels"] });
    queryClient.invalidateQueries({ queryKey: ["channel", channel.id] });
  };
  const preference = useMutation({
    mutationFn: (value: NotifyPreference) => setChannelNotify(channel.id, value),
    onSuccess: refresh,
  });
  const details = useMutation({
    mutationFn: () =>
      updateChannel(channel.id, {
        name: name.trim() !== (channel.name ?? "") ? name.trim() : undefined,
        topic: topic.trim() !== (channel.topic ?? "") ? topic.trim() : undefined,
      }),
    onSuccess: () => {
      refresh();
      setSaved(true);
    },
  });

  function choose(value: NotifyPreference) {
    setNotify(value);
    preference.mutate(value);
  }

  function save(e: FormEvent) {
    e.preventDefault();
    setSaved(false);
    details.mutate();
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50">
      <div
        role="dialog"
        aria-modal="true"
        aria-label="Channel settings"
        className="w-full max-w-md space-y-6 rounded-lg bg-white p-6 shadow-xl dark:bg-gray-800"
      >
        <div className="flex items-center justify-between">
          <h3 className="text-lg font-semibold text-gray-900 dark:text-gray-100">Channel settings</h3>
          <button
            onClick={onClose}
            aria-label="Close channel settings"
            className="rounded p-1 text-gray-400 hover:text-gray-600 dark:hover:text-gray-300"
          >
            <X className="h-5 w-5" />
          </button>
        </div>

        <fieldset className="space-y-2">
          <legend className="mb-1 text-sm font-medium text-gray-900 dark:text-gray-100">Notify me about</legend>
          {PREFERENCES.map((p) => (
            <label key={p.value} className="flex cursor-pointer items-start gap-2 text-sm">
              <input
                type="radio"
                name="notify"
                value={p.value}
                checked={notify === p.value}
                onChange={() => choose(p.value)}
                className="mt-0.5"
              />
              <span>
                <span className="block text-gray-900 dark:text-gray-100">{p.label}</span>
                <span className="block text-xs text-gray-500 dark:text-gray-400">{p.hint}</span>
              </span>
            </label>
          ))}
          {preference.isError && (
            <p role="alert" className="text-sm text-red-600 dark:text-red-400">
              {preference.error.message}
            </p>
          )}
        </fieldset>

        {named && canEdit && (
          <form onSubmit={save} className="space-y-3 border-t border-gray-200 pt-4 dark:border-gray-700">
            <Input label="Name" required maxLength={128} value={name} onChange={(e) => setName(e.target.value)} />
            <Input
              label="Topic"
              maxLength={512}
              placeholder="What this channel is about"
              value={topic}
              onChange={(e) => setTopic(e.target.value)}
            />
            <div className="flex items-center gap-3">
              <Button type="submit" disabled={details.isPending || !name.trim()}>
                {details.isPending ? "Saving..." : "Save"}
              </Button>
              {saved && <span className="text-sm text-green-600 dark:text-green-400">Saved</span>}
              {details.isError && (
                <span role="alert" className="text-sm text-red-600 dark:text-red-400">
                  {details.error.message}
                </span>
              )}
            </div>
          </form>
        )}
      </div>
    </div>
  );
}
