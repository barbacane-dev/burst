import { useEffect, useMemo } from "react";
import { Outlet, useLocation, useNavigate } from "react-router-dom";
import { Sidebar } from "./sidebar";
import { MessageSquare } from "lucide-react";
import { useQueryClient } from "@tanstack/react-query";
import { useWsEvent } from "../../lib/ws/hooks";
import { wsClient } from "../../lib/ws/client";
import { trackActivity } from "../../lib/activity";
import { syncPush } from "../../lib/push";
import { showBrowserNotification } from "../../lib/notifications";
import { applyToUserList, type StatusChangedEvent } from "../../lib/status";
import { applyDndToUserList, type DndChangedEvent } from "../../lib/dnd";
import { throttle } from "../../lib/utils";
import type { Message, NotificationEvent, PaginatedResponse, User } from "../../lib/api/types";

/** How often, at most, incoming messages refresh the channel list. */
export const CHANNELS_REFRESH_MS = 2000;

export function MainLayout() {
  const queryClient = useQueryClient();
  const navigate = useNavigate();

  // Tells the server while this client is in use, so it holds pushes back.
  useEffect(() => {
    const tracker = trackActivity((active) => wsClient.send({ type: "activity", active }));
    const stopOnOpen = wsClient.onOpen(() => tracker.resend());
    return () => {
      stopOnOpen();
      tracker.stop();
    };
  }, []);

  // A clicked push asks the open window to route to its channel or thread.
  useEffect(() => {
    const serviceWorkers = navigator.serviceWorker;
    if (!serviceWorkers) return;
    const onMessage = (event: MessageEvent) => {
      if (event.data?.type === "navigate" && typeof event.data.url === "string" && /^\/(?!\/)/.test(event.data.url)) {
        navigate(event.data.url);
      }
    };
    serviceWorkers.addEventListener("message", onMessage);
    return () => serviceWorkers.removeEventListener("message", onMessage);
  }, [navigate]);

  useEffect(() => {
    syncPush().catch(() => {});
  }, []);

  // Keeps unread counts current. It does not notify: every member receives
  // this event, including the author, whatever their channel preference.
  // Every member of every channel gets this event, so a busy team would have
  // each client fetch its channel list once per message: once every two
  // seconds at most is enough for the unread counts.
  const refreshChannels = useMemo(
    () => throttle(() => queryClient.invalidateQueries({ queryKey: ["channels"] }), CHANNELS_REFRESH_MS),
    [queryClient],
  );
  useWsEvent<{ type: string; channelId: string; message: Message }>("message.created", refreshChannels);

  // The server sends this only to the member it has decided to notify.
  useWsEvent<NotificationEvent>("notification.created", (ev) => {
    showBrowserNotification(notificationTitle(ev), ev.preview || "sent a file", {
      tag: ev.channelId,
      onClick: () => navigate(`/channels/${ev.channelId}`),
    });
  });

  useWsEvent<StatusChangedEvent>("user.status_changed", (ev) => {
    queryClient.setQueryData<PaginatedResponse<User>>(["users"], (list) =>
      applyToUserList(list, ev),
    );
  });

  useWsEvent<DndChangedEvent>("user.dnd_changed", (ev) => {
    queryClient.setQueryData<PaginatedResponse<User>>(["users"], (list) =>
      applyDndToUserList(list, ev),
    );
  });

  // On a phone the channel list is the home screen, and what is opened from
  // it takes the whole width.
  const atHome = useLocation().pathname === "/";

  return (
    <div className="flex h-dvh bg-white dark:bg-gray-950">
      <a
        href="#main-content"
        className="sr-only focus:not-sr-only focus:absolute focus:z-50 focus:rounded-md focus:bg-indigo-600 focus:px-4 focus:py-2 focus:text-white"
      >
        Skip to content
      </a>
      <div className={`${atHome ? "flex w-full" : "hidden"} md:flex md:w-64 md:shrink-0`}>
        <Sidebar />
      </div>
      <main id="main-content" className={`${atHome ? "hidden" : "flex"} min-w-0 flex-1 flex-col md:flex`}>
        <Outlet />
      </main>
    </div>
  );
}

export function WelcomeView() {
  return (
    <div className="flex flex-1 items-center justify-center">
      <div className="text-center text-gray-400 dark:text-gray-500">
        <MessageSquare className="mx-auto mb-3 h-12 w-12" />
        <p className="text-lg font-medium">Welcome to Burst</p>
        <p className="text-sm">
          Select a channel or create one to get started.
        </p>
      </div>
    </div>
  );
}

/** "Alice in #general", or just "Alice" for a direct message. */
function notificationTitle(ev: NotificationEvent): string {
  return ev.channelName ? `${ev.authorName} in #${ev.channelName}` : ev.authorName;
}
