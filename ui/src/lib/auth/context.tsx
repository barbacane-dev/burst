import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { apiFetch, setAccessToken, getAccessToken } from "../api/client";
import { setRefresher } from "../api/refresh";
import type { User } from "../api/types";
import { queryClient } from "../query-client";
import { wsClient } from "../ws/client";
import { endPushOnSignOut } from "../push";
import { AuthContext } from "./auth-context";
import { withStatus, type StatusChangedEvent } from "../status";
import { withDnd, type DndChangedEvent } from "../dnd";
import {
  hasLocalSession,
  isLocalAccountsEnabled,
  refreshSession,
  signIn,
  signOut,
  type AuthTokens,
} from "./local";

export { AuthContext } from "./auth-context";

/** Seconds before the access token expires that a Burst session is refreshed. */
const REFRESH_LEAD_SECS = 60;

/** Seconds until a JWT's `exp`, or `null` when it carries none. */
function secondsLeft(jwt: string): number | null {
  try {
    const payload = JSON.parse(atob(jwt.split(".")[1].replace(/-/g, "+").replace(/_/g, "/")));
    return typeof payload.exp === "number" ? payload.exp - Date.now() / 1000 : null;
  } catch {
    return null;
  }
}

/** A Burst session this browser can resume from its refresh cookie. */
function canResumeLocalSession(): boolean {
  return isLocalAccountsEnabled() && hasLocalSession();
}

export function AuthProvider({ children }: { children: ReactNode }) {
  const [user, setUser] = useState<User | null>(null);
  const [isLoading, setIsLoading] = useState(
    () => Boolean(getAccessToken()) || canResumeLocalSession(),
  );
  const renewalTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const renew = useRef<() => Promise<boolean>>(async () => false);

  const fetchMe = useCallback(async () => {
    const me = await apiFetch<User>("/users/me");
    setUser(me);
  }, []);

  const scheduleRenewal = useCallback((seconds: number) => {
    if (renewalTimer.current) clearTimeout(renewalTimer.current);
    const delay = Math.max(seconds - REFRESH_LEAD_SECS, 1) * 1000;
    renewalTimer.current = setTimeout(() => void renew.current(), delay);
  }, []);

  const applyTokens = useCallback(
    (tokens: AuthTokens) => {
      setAccessToken(tokens.accessToken);
      scheduleRenewal(tokens.expiresIn);
    },
    [scheduleRenewal],
  );

  // Renews a Burst session from its cookie. An ended session signs out; a
  // failed request keeps the session for the next attempt.
  useEffect(() => {
    renew.current = async () => {
      let tokens: AuthTokens | null;
      try {
        tokens = await refreshSession();
      } catch {
        return false;
      }
      if (!tokens) {
        if (renewalTimer.current) clearTimeout(renewalTimer.current);
        setAccessToken(null);
        setUser(null);
        return false;
      }
      applyTokens(tokens);
      return true;
    };
    setRefresher(() => (hasLocalSession() ? renew.current() : Promise.resolve(false)));
    return () => {
      setRefresher(null);
      if (renewalTimer.current) clearTimeout(renewalTimer.current);
    };
  }, [applyTokens]);

  // On mount: restore the session from the access token in sessionStorage,
  // or else from a Burst session's refresh cookie.
  const hasToken = Boolean(getAccessToken());
  useEffect(() => {
    const resume = !hasToken && canResumeLocalSession();
    if (!hasToken && !resume) {
      return;
    }

    let stopHeartbeat: (() => void) | null = null;
    let cancelled = false;

    const token = getAccessToken();
    const left = token && hasLocalSession() ? secondsLeft(token) : null;
    if (left !== null) {
      scheduleRenewal(left);
    }

    const ready = resume
      ? renew.current().then((renewed) => {
          if (!renewed) throw new Error("no session");
        })
      : Promise.resolve();

    ready
      .then(fetchMe)
      .then(() => {
        if (!cancelled) {
          wsClient.connect();
          stopHeartbeat = wsClient.startHeartbeat();
        }
      })
      .catch(() => {
        if (!cancelled) {
          setAccessToken(null);
          setUser(null);
        }
      })
      .finally(() => {
        if (!cancelled) setIsLoading(false);
      });

    return () => {
      cancelled = true;
      stopHeartbeat?.();
    };
  }, [fetchMe, hasToken, scheduleRenewal]);

  // Keeps the signed-in user's own status current when it is changed elsewhere.
  useEffect(
    () =>
      wsClient.on("user.status_changed", (e) => {
        const event = e as StatusChangedEvent;
        setUser((u) => (u && u.id === event.userId ? withStatus(u, event) : u));
      }),
    [],
  );

  // Keeps the signed-in user's own do-not-disturb current when it is changed elsewhere.
  useEffect(
    () =>
      wsClient.on("user.dnd_changed", (e) => {
        const event = e as DndChangedEvent;
        setUser((u) => (u && u.id === event.userId ? withDnd(u, event) : u));
      }),
    [],
  );

  const startLocalSession = useCallback(
    async (tokens: AuthTokens) => {
      applyTokens(tokens);
      wsClient.connect();
      await fetchMe();
    },
    [applyTokens, fetchMe],
  );

  const login = useCallback(
    async (username: string, password: string) => {
      await startLocalSession(await signIn(username, password));
    },
    [startLocalSession],
  );

  // A token the server refuses is not kept: a reload would try it again.
  const loginWithToken = useCallback(
    async (token: string) => {
      setAccessToken(token);
      wsClient.connect();
      try {
        await fetchMe();
      } catch (err) {
        wsClient.disconnect();
        setAccessToken(null);
        throw err;
      }
    },
    [fetchMe],
  );

  const logout = useCallback(() => {
    // Before the token is cleared: removing the subscription needs it.
    void endPushOnSignOut();
    if (hasLocalSession()) {
      void signOut().catch(() => {});
    }
    if (renewalTimer.current) clearTimeout(renewalTimer.current);
    wsClient.disconnect();
    wsClient.reset();
    queryClient.clear();
    setAccessToken(null);
    setUser(null);
  }, []);

  return (
    <AuthContext.Provider
      value={{
        user,
        isLoading,
        login,
        loginWithToken,
        startLocalSession,
        logout,
        updateUser: setUser,
      }}
    >
      {children}
    </AuthContext.Provider>
  );
}
