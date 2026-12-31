import { useEffect, useId, useLayoutEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import { createPortal } from "react-dom";
import { useNavigate } from "react-router-dom";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { BellOff, MessageCircle, Settings } from "lucide-react";
import { Avatar } from "./ui/avatar";
import { Button } from "./ui/button";
import { listUsers } from "../lib/api/users";
import { createDm } from "../lib/api/channels";
import { useAuth } from "../lib/auth/use-auth";
import { activeStatus } from "../lib/status";
import { quietUntil } from "../lib/dnd";
import { can } from "../lib/permissions";

/** A time today as "14:30", another day with its date. */
function when(date: Date): string {
  const today = new Date().toDateString() === date.toDateString();
  return today
    ? date.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })
    : date.toLocaleString([], { dateStyle: "medium", timeStyle: "short" });
}

/**
 * Opens the profile card of `userId` when clicked. `children` is what is
 * clicked, an avatar or a name; `label` names the button when `children`
 * shows no text.
 */
export function UserCardTrigger({
  userId,
  name,
  label,
  className,
  children,
}: {
  userId: string;
  /** Shown until the user list has loaded. */
  name: string;
  label?: string;
  className?: string;
  children: ReactNode;
}) {
  const [open, setOpen] = useState(false);
  const trigger = useRef<HTMLButtonElement>(null);
  return (
    <>
      <button
        ref={trigger}
        type="button"
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-label={label}
        onClick={() => setOpen((o) => !o)}
        className={`rounded focus:outline-none focus-visible:ring-2 focus-visible:ring-indigo-500 ${className ?? ""}`}
      >
        {children}
      </button>
      {open && (
        <UserCard
          userId={userId}
          name={name}
          anchor={trigger}
          onClose={(restoreFocus) => {
            setOpen(false);
            if (restoreFocus) trigger.current?.focus();
          }}
        />
      )}
    </>
  );
}

const GAP = 6;
const MARGIN = 8;

/**
 * Who someone is and whether they are reachable: picture, names, status,
 * do not disturb, and a way to message them. It reads the shared user list,
 * which live events keep current.
 */
function UserCard({
  userId,
  name,
  anchor,
  onClose,
}: {
  userId: string;
  name: string;
  anchor: RefObject<HTMLButtonElement | null>;
  onClose: (restoreFocus: boolean) => void;
}) {
  const { user: me } = useAuth();
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const card = useRef<HTMLDivElement>(null);
  const titleId = useId();
  const [position, setPosition] = useState<{ top: number; left: number } | null>(null);

  const { data: user } = useQuery({
    queryKey: ["users"],
    queryFn: () => listUsers(),
    staleTime: 60_000,
    select: (list) => list.items.find((u) => u.id === userId),
  });

  const message = useMutation({
    mutationFn: () => createDm(userId),
    onSuccess: (channel) => {
      queryClient.invalidateQueries({ queryKey: ["channels"] });
      onClose(false);
      navigate(`/channels/${channel.id}`);
    },
  });

  // Below the trigger, or above it when there is no room, within the window.
  useLayoutEffect(() => {
    const trigger = anchor.current?.getBoundingClientRect();
    const box = card.current?.getBoundingClientRect();
    if (!trigger || !box) return;
    const below = trigger.bottom + GAP;
    const top = below + box.height > window.innerHeight - MARGIN ? Math.max(MARGIN, trigger.top - GAP - box.height) : below;
    const left = Math.min(Math.max(MARGIN, trigger.left), window.innerWidth - box.width - MARGIN);
    setPosition({ top, left });
  }, [anchor]);

  // The latest callback, so a parent's re-render neither re-subscribes nor
  // moves the focus.
  const close = useRef(onClose);
  useEffect(() => {
    close.current = onClose;
  });

  useEffect(() => {
    card.current?.focus();
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") close.current(true);
    };
    const onPointer = (e: PointerEvent) => {
      const target = e.target as Node;
      if (!card.current?.contains(target) && !anchor.current?.contains(target)) close.current(false);
    };
    // A scroll would leave the card beside nothing.
    const onScroll = (e: Event) => {
      if (!card.current?.contains(e.target as Node)) close.current(false);
    };
    document.addEventListener("keydown", onKey);
    document.addEventListener("pointerdown", onPointer);
    window.addEventListener("scroll", onScroll, true);
    window.addEventListener("resize", onScroll);
    return () => {
      document.removeEventListener("keydown", onKey);
      document.removeEventListener("pointerdown", onPointer);
      window.removeEventListener("scroll", onScroll, true);
      window.removeEventListener("resize", onScroll);
    };
  }, [anchor]);

  const status = activeStatus(user);
  const statusEnds = status && user?.statusExpiresAt ? new Date(user.statusExpiresAt) : undefined;
  const quiet = quietUntil(user);
  const isMe = me?.id === userId;
  const canMessage = !isMe && !!me && can({ instance: me.role }, "startDirectMessage");

  return createPortal(
    <div
      ref={card}
      role="dialog"
      aria-labelledby={titleId}
      tabIndex={-1}
      style={position ?? { top: 0, left: 0, visibility: "hidden" }}
      className="fixed z-50 w-72 max-w-[calc(100vw-1rem)] rounded-lg border border-gray-200 bg-white p-4 shadow-xl outline-none dark:border-gray-700 dark:bg-gray-800"
    >
      <div className="flex items-center gap-3">
        <Avatar name={user?.displayName ?? name} src={user?.avatarUrl} size="xl" />
        <div className="min-w-0">
          <p id={titleId} className="truncate text-base font-semibold text-gray-900 dark:text-gray-100">
            {user?.displayName ?? name}
          </p>
          {user && (
            <p className="truncate text-sm text-gray-500 dark:text-gray-400">
              @{user.username}
              {user.isBot && " · Bot"}
            </p>
          )}
        </div>
      </div>

      {status && (
        <p className="mt-3 text-sm text-gray-700 dark:text-gray-300">
          {status.emoji && <span className="mr-1">{status.emoji}</span>}
          {status.text}
          {statusEnds && <span className="text-gray-500 dark:text-gray-400"> · until {when(statusEnds)}</span>}
        </p>
      )}

      {quiet && (
        <p className="mt-2 flex items-center gap-1.5 text-sm text-gray-500 dark:text-gray-400">
          <BellOff className="h-3.5 w-3.5" aria-hidden />
          Do not disturb until {when(quiet)}
        </p>
      )}

      {canMessage && (
        <Button className="mt-4 w-full" onClick={() => message.mutate()} disabled={message.isPending}>
          <MessageCircle className="mr-2 h-4 w-4" aria-hidden />
          Message
        </Button>
      )}
      {isMe && (
        <Button
          variant="secondary"
          className="mt-4 w-full"
          onClick={() => {
            onClose(false);
            navigate("/settings");
          }}
        >
          <Settings className="mr-2 h-4 w-4" aria-hidden />
          Edit your profile
        </Button>
      )}
      {message.isError && (
        <p role="alert" className="mt-2 text-xs text-red-600 dark:text-red-400">
          The conversation could not be opened.
        </p>
      )}
    </div>,
    document.body,
  );
}
