import {
  useState,
  useRef,
  useEffect,
  useCallback,
  useMemo,
} from "react";
import { useParams } from "react-router-dom";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Hash, Lock, MessageCircle, Pin, Settings, Users } from "lucide-react";
import {
  getChannel,
  listMembers,
  listMessages,
  markChannelRead,
} from "../lib/api/channels";
import { useAuth } from "../lib/auth/use-auth";
import { Spinner } from "../components/ui/spinner";
import { MessageBubble } from "../components/message/message-bubble";
import { MessageComposer } from "../components/message/message-composer";
import { ThreadPanel } from "../components/channel/thread-panel";
import { BackToChannels } from "../components/layout/back-to-channels";
import { PinnedMessagesPanel } from "../components/channel/pinned-messages-panel";
import { MembersPanel } from "../components/channel/members-panel";
import { ChannelSettingsDialog } from "../components/channel/channel-settings";
import { can } from "../lib/permissions";
import { useUsersById } from "../lib/hooks/use-users-by-id";
import { useChannelWsSync } from "../lib/hooks/use-channel-ws-sync";
import { useThreadParam } from "../lib/hooks/use-thread-param";
import { resolveDmPartnerName } from "../lib/hooks/use-dm-label";
import type { Channel, ChannelMember, Message, PaginatedResponse } from "../lib/api/types";
import { Virtuoso, type VirtuosoHandle } from "react-virtuoso";
import { useTypingIndicator } from "../lib/ws/hooks";

export function ChannelPage() {
  const { channelId } = useParams<{ channelId: string }>();
  const { user } = useAuth();
  const queryClient = useQueryClient();
  const [threadMessageId, setThreadMessageId] = useState<string | null>(null);
  const [showPins, setShowPins] = useState(false);
  const [showMembers, setShowMembers] = useState(false);
  const [showSettings, setShowSettings] = useState(false);

  // Starts from the sidebar's copy, and follows changes such as archiving:
  // they invalidate this query.
  const { data: channel } = useQuery<Channel>({
    queryKey: ["channel", channelId],
    queryFn: () => getChannel(channelId!),
    enabled: !!channelId,
    initialData: () =>
      queryClient
        .getQueryData<PaginatedResponse<Channel>>(["channels"])
        ?.items.find((ch) => ch.id === channelId),
    staleTime: 30_000,
  });
  const isDm = channel?.kind === "dm" || channel?.kind === "group_dm";

  // ── User display-name lookup ───────────────────────────────────────────────

  const { usersById, picturesById, users } = useUsersById();

  // ── DM title: resolve the other participant's display name ─────────────────

  const { data: members } = useQuery<ChannelMember[]>({
    queryKey: ["members", channelId],
    queryFn: () => listMembers(channelId!),
    enabled: !!channelId,
    staleTime: 60_000,
  });

  // The reader's standing here: whether they may edit the channel and delete
  // others' messages.
  const actor = {
    instance: user?.role ?? "guest",
    channel: members?.find((m) => m.userId === user?.id)?.role,
  } as const;
  const canDeleteOthers = can(actor, "deleteOthersMessage");

  function channelTitle(): string {
    if (!channel) return "Loading...";
    if (isDm) return resolveDmPartnerName(members, user?.id, usersById);
    return channel.name ?? "#unnamed";
  }

  // ── Messages ───────────────────────────────────────────────────────────────

  const { data, isLoading } = useQuery<PaginatedResponse<Message>>({
    queryKey: ["messages", channelId],
    queryFn: () => listMessages(channelId!),
    enabled: !!channelId,
    staleTime: Infinity,
  });

  const sorted = useMemo(() => [...(data?.items ?? [])].reverse(), [data?.items]);

  const virtuosoRef = useRef<VirtuosoHandle>(null);
  const prevCountRef = useRef(0);
  useEffect(() => {
    if (sorted.length > prevCountRef.current && sorted.length > 0) {
      virtuosoRef.current?.scrollToIndex({ index: sorted.length - 1, behavior: "auto" });
    }
    prevCountRef.current = sorted.length;
  }, [sorted.length]);

  // Mark channel as read when visiting; refresh sidebar unread counts
  useEffect(() => {
    if (!channelId) return;
    markChannelRead(channelId).then(() => {
      queryClient.invalidateQueries({ queryKey: ["channels"] });
    });
  }, [channelId, queryClient]);

  // ── Live message & reaction sync via WebSocket ──────────────────────────

  useChannelWsSync(channelId, threadMessageId);

  // ── Typing indicator ──────────────────────────────────────────────────────

  const { typingUsers, sendTypingStart, sendTypingStop } = useTypingIndicator(channelId ?? "", user?.id);

  // The right side holds one panel at a time: opening one closes the others.
  const openThread = useCallback((messageId: string) => {
    setThreadMessageId(messageId);
    setShowMembers(false);
    setShowPins(false);
  }, []);
  useThreadParam(openThread);

  const closeThread = useCallback(() => {
    setThreadMessageId(null);
  }, []);

  return (
    <div className="flex flex-1 overflow-hidden">
      <div className="flex flex-1 flex-col min-w-0">
        <header className="flex h-14 items-center border-b border-gray-200 px-4 dark:border-gray-700">
          <BackToChannels />
          {isDm
            ? <MessageCircle className="mr-2 h-5 w-5 text-gray-400" />
            : channel?.kind === "private"
              ? <Lock aria-label="Private" className="mr-2 h-5 w-5 text-gray-400" />
              : <Hash className="mr-2 h-5 w-5 text-gray-400" />
          }
          <h2 className="min-w-0 truncate text-base font-semibold text-gray-900 dark:text-gray-100">
            {channelTitle()}
          </h2>
          {channel?.topic && (
            <span className="ml-3 hidden min-w-0 truncate text-sm text-gray-500 md:inline dark:text-gray-400">
              {channel.topic}
            </span>
          )}
          <div className="ml-auto flex shrink-0 items-center gap-1">
            <button
              onClick={() => setShowSettings(true)}
              disabled={!channel}
              className="rounded p-1.5 text-gray-400 hover:bg-gray-100 hover:text-gray-600 dark:hover:bg-gray-800"
              title="Channel settings"
              aria-label="Channel settings"
            >
              <Settings className="h-4 w-4" />
            </button>
            <button
              onClick={() => {
                setShowMembers(!showMembers);
                setShowPins(false);
                setThreadMessageId(null);
              }}
              className={`rounded p-1.5 ${showMembers ? "bg-indigo-100 text-indigo-600 dark:bg-indigo-900/30 dark:text-indigo-400" : "text-gray-400 hover:bg-gray-100 hover:text-gray-600 dark:hover:bg-gray-800"}`}
              title="Members"
              aria-label="Toggle members"
            >
              <Users className="h-4 w-4" />
            </button>
            <button
              onClick={() => {
                setShowPins(!showPins);
                setShowMembers(false);
                setThreadMessageId(null);
              }}
              className={`rounded p-1.5 ${showPins ? "bg-indigo-100 text-indigo-600 dark:bg-indigo-900/30 dark:text-indigo-400" : "text-gray-400 hover:bg-gray-100 hover:text-gray-600 dark:hover:bg-gray-800"}`}
              title="Pinned messages"
              aria-label="Toggle pinned messages"
            >
              <Pin className="h-4 w-4" />
            </button>
          </div>
        </header>

        <div className="flex-1 overflow-hidden px-4 py-2" role="log" aria-label="Messages" aria-live="polite">
          {isLoading ? (
            <div className="flex h-full items-center justify-center">
              <Spinner className="h-6 w-6 text-indigo-600" />
            </div>
          ) : sorted.length === 0 ? (
            <div className="flex h-full items-center justify-center">
              <div className="text-center text-gray-400 dark:text-gray-500">
                <p className="text-lg font-medium">No messages yet</p>
                <p className="text-sm">Be the first to say something!</p>
              </div>
            </div>
          ) : (
            <Virtuoso
              ref={virtuosoRef}
              data={sorted}
              initialTopMostItemIndex={sorted.length - 1}
              followOutput="smooth"
              itemContent={(_index, msg) => (
                <MessageBubble
                  key={msg.id}
                  message={msg}
                  currentUserId={user?.id ?? ""}
                  channelId={channelId!}
                  usersById={usersById}
                  picturesById={picturesById}
                  canDeleteOthers={canDeleteOthers}
                  onOpenThread={() => openThread(msg.id)}
                  isThreadOpen={threadMessageId === msg.id}
                />
              )}
            />
          )}
        </div>

        {typingUsers.size > 0 && (
          <div className="px-4 py-1 text-xs text-gray-400 dark:text-gray-500" aria-live="polite" role="status">
            {[...typingUsers]
              .map((id) => usersById.get(id) ?? id.replace("usr_", "").slice(0, 8))
              .join(", ")}{" "}
            {typingUsers.size === 1 ? "is" : "are"} typing...
          </div>
        )}

        {channelId && (
          <MessageComposer
            channelId={channelId}
            onTypingStart={sendTypingStart}
            onTypingStop={sendTypingStop}
            users={users}
          />
        )}
      </div>

      {threadMessageId && channelId && (
        <ThreadPanel
          channelId={channelId}
          threadMessageId={threadMessageId}
          currentUserId={user?.id ?? ""}
          usersById={usersById}
          picturesById={picturesById}
          canDeleteOthers={canDeleteOthers}
          onClose={closeThread}
        />
      )}

      {showMembers && channel && user && (
        <MembersPanel
          channel={channel}
          currentUser={user}
          users={users}
          onClose={() => setShowMembers(false)}
        />
      )}

      {showPins && channelId && (
        <PinnedMessagesPanel
          channelId={channelId}
          usersById={usersById}
          onClose={() => setShowPins(false)}
        />
      )}
      {showSettings && channel && (
        <ChannelSettingsDialog
          channel={channel}
          canEdit={can(actor, "editChannel")}
          onClose={() => setShowSettings(false)}
        />
      )}
    </div>
  );
}
