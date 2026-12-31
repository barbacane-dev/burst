import { useState, useCallback } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Smile, MessageSquare, Pin, Pencil, Trash2 } from "lucide-react";
import { addReaction, removeReaction, pinMessage, editMessage, deleteMessage } from "../../lib/api/channels";
import { addReactionLocally, removeReactionLocally } from "../../lib/reactions";
import { formatTime } from "../../lib/format";
import { Avatar } from "../ui/avatar";
import { AttachmentPreview } from "../attachment-preview";
import { EmojiPickerDropdown } from "./emoji-picker-dropdown";
import { MarkdownContent } from "./markdown-content";
import { ReactionPill } from "./reaction-pill";
import type { Message, PaginatedResponse } from "../../lib/api/types";
import { UserStatusEmoji } from "../ui/user-status";
import { DndIndicator } from "../ui/dnd-indicator";
import { UserCardTrigger } from "../user-card";

export function MessageBubble({
  message,
  currentUserId,
  channelId,
  threadId,
  usersById,
  picturesById,
  onOpenThread,
  showThreadButton = true,
  isThreadOpen = false,
  canDeleteOthers = false,
}: {
  message: Message;
  currentUserId: string;
  channelId: string;
  threadId?: string;
  usersById: Map<string, string>;
  /** The authors' pictures, by user ID. */
  picturesById?: Map<string, string>;
  onOpenThread?: () => void;
  showThreadButton?: boolean;
  isThreadOpen?: boolean;
  /** Whether the reader moderates the channel, and may delete others' messages. */
  canDeleteOthers?: boolean;
}) {
  const isDeleted = !!message.deletedAt;
  const [showPicker, setShowPicker] = useState(false);
  const [editing, setEditing] = useState<string | null>(null);
  const [confirmingDelete, setConfirmingDelete] = useState(false);
  const queryClient = useQueryClient();
  const isOwn = message.userId === currentUserId;

  /** Replaces this message in the list it belongs to. */
  const replaceLocally = useCallback(
    (update: (m: Message) => Message) => {
      const key: unknown[] = threadId ? ["thread", threadId] : ["messages", channelId];
      queryClient.setQueryData<PaginatedResponse<Message>>(key, (old) =>
        old ? { ...old, items: old.items.map((m) => (m.id === message.id ? update(m) : m)) } : old,
      );
    },
    [queryClient, message.id, channelId, threadId],
  );

  const editMutation = useMutation({
    mutationFn: (content: string) => editMessage(channelId, message.id, content),
    onSuccess: (updated) => {
      replaceLocally(() => updated);
      setEditing(null);
    },
  });

  const deleteMutation = useMutation({
    mutationFn: () => deleteMessage(channelId, message.id),
    onSuccess: () => {
      replaceLocally((m) => ({ ...m, deletedAt: new Date().toISOString() }));
      setConfirmingDelete(false);
    },
  });

  function saveEdit() {
    const content = editing?.trim();
    if (!content || content === message.content) {
      setEditing(null);
      return;
    }
    editMutation.mutate(content);
  }

  const reactionMutation = useMutation({
    mutationFn: ({ emoji, hasReacted }: { emoji: string; hasReacted: boolean }) =>
      hasReacted
        ? removeReaction(channelId, message.id, emoji)
        : addReaction(channelId, message.id, emoji),
    onError: () => {
      // Roll back optimistic update on failure
      const cacheKey: unknown[] = threadId ? ["thread", threadId] : ["messages", channelId];
      queryClient.invalidateQueries({ queryKey: cacheKey });
    },
  });

  const pinMutation = useMutation({
    mutationFn: () => pinMessage(channelId, message.id),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ["pins", channelId] }),
  });

  const toggleReaction = useCallback(function toggleReaction(emoji: string) {
    const existing = message.reactions.find((r) => r.emoji === emoji);
    const hasReacted = existing?.userIds.includes(currentUserId) ?? false;
    const cacheKey: unknown[] = threadId ? ["thread", threadId] : ["messages", channelId];
    queryClient.setQueryData<PaginatedResponse<Message>>(
      cacheKey,
      (old) =>
        old
          ? {
              ...old,
              items: old.items.map((m) =>
                m.id === message.id
                  ? hasReacted
                    ? removeReactionLocally(m, emoji, currentUserId)
                    : addReactionLocally(m, emoji, currentUserId)
                  : m,
              ),
            }
          : old,
    );
    reactionMutation.mutate({ emoji, hasReacted });
    setShowPicker(false);
  }, [message, currentUserId, channelId, threadId, queryClient, reactionMutation]);

  const displayName = usersById.get(message.userId) ?? message.userId.replace("usr_", "").slice(0, 8);

  return (
    <div
      role="listitem"
      aria-label={`Message from ${displayName}`}
      // Focusable, so a tap or the keyboard reaches the actions hover shows.
      tabIndex={0}
      className={`group relative flex items-start gap-3 rounded-md px-2 py-1.5 outline-none hover:bg-gray-50 focus-within:bg-gray-50 dark:hover:bg-gray-900/50 dark:focus-within:bg-gray-900/50 ${
        isThreadOpen ? "bg-indigo-50/50 dark:bg-indigo-900/10" : ""
      }`}
    >
      <UserCardTrigger userId={message.userId} name={displayName} label={`Profile of ${displayName}`} className="shrink-0">
        <Avatar name={displayName} src={picturesById?.get(message.userId)} size="sm" />
      </UserCardTrigger>
      <div className="min-w-0 flex-1">
        <div className="flex items-baseline gap-2">
          <UserCardTrigger
            userId={message.userId}
            name={displayName}
            className="text-sm font-semibold text-gray-900 hover:underline dark:text-gray-100"
          >
            {displayName}
          </UserCardTrigger>
          <UserStatusEmoji userId={message.userId} />
          <DndIndicator userId={message.userId} />
          <time className="text-xs text-gray-400 dark:text-gray-500">
            {formatTime(message.createdAt)}
          </time>
          {message.editedAt && (
            <span className="text-xs text-gray-400 dark:text-gray-500">(edited)</span>
          )}
        </div>

        {isDeleted ? (
          <p className="text-sm italic text-gray-400 dark:text-gray-500">
            This message was deleted
          </p>
        ) : editing !== null ? (
          <div className="mt-1 space-y-1">
            <textarea
              aria-label="Edit message"
              value={editing}
              autoFocus
              rows={Math.min(8, Math.max(2, editing.split("\n").length))}
              onChange={(e) => setEditing(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !e.shiftKey) {
                  e.preventDefault();
                  saveEdit();
                } else if (e.key === "Escape") {
                  setEditing(null);
                }
              }}
              className="block w-full resize-none rounded-md border border-gray-300 bg-white px-2 py-1 text-sm text-gray-900 focus:border-indigo-500 focus:outline-none dark:border-gray-600 dark:bg-gray-800 dark:text-gray-100"
            />
            <div className="flex items-center gap-2 text-xs">
              <button
                onClick={saveEdit}
                disabled={editMutation.isPending}
                className="rounded bg-indigo-600 px-2 py-1 font-medium text-white hover:bg-indigo-500 disabled:opacity-50"
              >
                Save
              </button>
              <button onClick={() => setEditing(null)} className="rounded px-2 py-1 text-gray-600 hover:bg-gray-100 dark:text-gray-300 dark:hover:bg-gray-700">
                Cancel
              </button>
              <span className="text-gray-400">Enter to save, Escape to cancel</span>
              {editMutation.isError && (
                <span role="alert" className="text-red-600 dark:text-red-400">{editMutation.error.message}</span>
              )}
            </div>
          </div>
        ) : (
          <MarkdownContent content={message.content} />
        )}

        {confirmingDelete && !isDeleted && (
          <div role="alertdialog" aria-label="Delete this message?" className="mt-1 flex items-center gap-2 text-xs">
            <span className="text-gray-700 dark:text-gray-300">Delete this message?</span>
            <button
              onClick={() => deleteMutation.mutate()}
              disabled={deleteMutation.isPending}
              className="rounded bg-red-600 px-2 py-1 font-medium text-white hover:bg-red-500 disabled:opacity-50"
            >
              Delete
            </button>
            <button onClick={() => setConfirmingDelete(false)} className="rounded px-2 py-1 text-gray-600 hover:bg-gray-100 dark:text-gray-300 dark:hover:bg-gray-700">
              Cancel
            </button>
            {deleteMutation.isError && (
              <span role="alert" className="text-red-600 dark:text-red-400">{deleteMutation.error.message}</span>
            )}
          </div>
        )}

        {/* Attachments */}
        {!isDeleted && message.attachments?.length > 0 && (
          <div className="mt-1 flex flex-col gap-1">
            {message.attachments.map((att) => (
              <AttachmentPreview key={att.id} attachment={att} />
            ))}
          </div>
        )}

        {/* Reactions */}
        {message.reactions.length > 0 && (
          <div className="mt-1 flex flex-wrap gap-1">
            {message.reactions.map((r) => (
              <ReactionPill
                key={r.emoji}
                reaction={r}
                currentUserId={currentUserId}
                onClick={() => toggleReaction(r.emoji)}
              />
            ))}
          </div>
        )}

        {/* Thread reply count */}
        {showThreadButton && !isDeleted && message.replyCount > 0 && (
          <button
            onClick={onOpenThread}
            className="mt-1 text-xs text-indigo-600 hover:underline dark:text-indigo-400"
          >
            {message.replyCount} {message.replyCount === 1 ? "reply" : "replies"}
          </button>
        )}
      </div>

      {/* Hover actions */}
      {!isDeleted && editing === null && (
        <div className="absolute right-2 top-1 hidden items-center gap-1 rounded-md border border-gray-200 bg-white p-0.5 shadow-sm group-hover:flex group-focus-within:flex dark:border-gray-700 dark:bg-gray-800">
          <div className="relative">
            <button
              onClick={() => setShowPicker((p) => !p)}
              className="rounded p-1 text-gray-400 hover:bg-gray-100 hover:text-gray-600 dark:hover:bg-gray-700"
              title="Add reaction"
            >
              <Smile className="h-4 w-4" />
            </button>
            {showPicker && (
              <EmojiPickerDropdown
                onSelect={toggleReaction}
                onClose={() => setShowPicker(false)}
              />
            )}
          </div>
          <button
            onClick={() => pinMutation.mutate()}
            className="rounded p-1 text-gray-400 hover:bg-gray-100 hover:text-gray-600 dark:hover:bg-gray-700"
            title="Pin message"
          >
            <Pin className="h-4 w-4" />
          </button>
          {showThreadButton && (
            <button
              onClick={onOpenThread}
              className="rounded p-1 text-gray-400 hover:bg-gray-100 hover:text-gray-600 dark:hover:bg-gray-700"
              title="Reply in thread"
            >
              <MessageSquare className="h-4 w-4" />
            </button>
          )}
          {isOwn && (
            <button
              onClick={() => setEditing(message.content)}
              className="rounded p-1 text-gray-400 hover:bg-gray-100 hover:text-gray-600 dark:hover:bg-gray-700"
              title="Edit message"
            >
              <Pencil className="h-4 w-4" />
            </button>
          )}
          {(isOwn || canDeleteOthers) && (
            <button
              onClick={() => setConfirmingDelete(true)}
              className="rounded p-1 text-gray-400 hover:bg-gray-100 hover:text-red-600 dark:hover:bg-gray-700"
              title="Delete message"
            >
              <Trash2 className="h-4 w-4" />
            </button>
          )}
        </div>
      )}
    </div>
  );
}
