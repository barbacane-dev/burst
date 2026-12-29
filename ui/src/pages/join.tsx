import { useEffect, useState, type FormEvent } from "react";
import { Link, Navigate, useNavigate } from "react-router-dom";
import { MessageSquare } from "lucide-react";
import { useAuth } from "../lib/auth/use-auth";
import { ApiError } from "../lib/api/client";
import {
  isOpenRegistration,
  lookUpInvitation,
  register,
  type InvitationSummary,
} from "../lib/auth/local";
import { Button } from "../components/ui/button";
import { Input } from "../components/ui/input";
import { Spinner } from "../components/ui/spinner";

const MIN_PASSWORD_LENGTH = 12;

/** The token after `#` in an invitation link; the browser never sends it. */
function tokenInLink(): string {
  return window.location.hash.slice(1);
}

/**
 * Creates an account: from an invitation link (`/invite#<token>`), with the
 * role it grants, or as a member while the instance's registration is open
 * (`/register`).
 */
export function JoinPage({ mode }: { mode: "invite" | "register" }) {
  const { startLocalSession } = useAuth();
  const navigate = useNavigate();
  const [token] = useState(() => (mode === "invite" ? tokenInLink() : ""));
  const [invitation, setInvitation] = useState<InvitationSummary | null>(null);
  const [invalid, setInvalid] = useState(mode === "invite" && !token);

  const [username, setUsername] = useState("");
  const [displayName, setDisplayName] = useState("");
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [confirmation, setConfirmation] = useState("");
  const [error, setError] = useState("");
  const [isSubmitting, setIsSubmitting] = useState(false);

  // The token leaves the address bar and the history once read.
  useEffect(() => {
    if (mode !== "invite" || !window.location.hash) return;
    window.history.replaceState(null, "", window.location.pathname + window.location.search);
  }, [mode]);

  useEffect(() => {
    if (mode !== "invite" || !token) return;
    let cancelled = false;
    lookUpInvitation(token)
      .then((summary) => {
        if (!cancelled) setInvitation(summary);
      })
      .catch(() => {
        if (!cancelled) setInvalid(true);
      });
    return () => {
      cancelled = true;
    };
  }, [mode, token]);

  if (mode === "register" && !isOpenRegistration()) {
    return <Navigate to="/login" replace />;
  }

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    setError("");
    if (password.length < MIN_PASSWORD_LENGTH) {
      setError(`The password needs at least ${MIN_PASSWORD_LENGTH} characters.`);
      return;
    }
    if (password !== confirmation) {
      setError("The passwords do not match.");
      return;
    }
    setIsSubmitting(true);
    try {
      const tokens = await register({
        invitationToken: token || undefined,
        username,
        password,
        displayName: displayName || undefined,
        email: email || undefined,
      });
      await startLocalSession(tokens);
      navigate("/", { replace: true });
    } catch (err) {
      if (err instanceof ApiError && err.problem.status === 401) {
        setInvalid(true);
      } else if (err instanceof ApiError && err.problem.status === 403) {
        setError("This instance creates accounts by invitation only.");
      } else if (err instanceof ApiError) {
        setError(err.problem.detail ?? err.problem.title);
      } else {
        setError("The account could not be created.");
      }
    } finally {
      setIsSubmitting(false);
    }
  }

  return (
    <div className="flex min-h-screen items-center justify-center bg-gray-50 px-4 py-8 dark:bg-gray-950">
      <div className="w-full max-w-sm space-y-6">
        <div className="text-center">
          <MessageSquare className="mx-auto h-10 w-10 text-indigo-600" />
          <h1 className="mt-3 text-2xl font-bold text-gray-900 dark:text-gray-100">
            {mode === "invite" ? "Join Burst" : "Create your account"}
          </h1>
          {invitation && (
            <p className="mt-2 text-sm text-gray-500 dark:text-gray-400">
              You are invited as a {invitation.role}. The invitation expires{" "}
              {new Date(invitation.expiresAt).toLocaleString()}.
            </p>
          )}
        </div>

        {invalid ? (
          <div
            role="alert"
            className="rounded-md bg-red-50 p-3 text-sm text-red-700 dark:bg-red-900/30 dark:text-red-400"
          >
            This invitation is invalid, used or expired. Ask an admin for a new one.{" "}
            <Link to="/login" className="font-medium underline">
              Sign in
            </Link>
          </div>
        ) : mode === "invite" && !invitation ? (
          <div className="flex justify-center">
            <Spinner className="h-6 w-6 text-indigo-600" />
          </div>
        ) : (
          <form onSubmit={handleSubmit} className="space-y-4">
            {error && (
              <div
                role="alert"
                className="rounded-md bg-red-50 p-3 text-sm text-red-700 dark:bg-red-900/30 dark:text-red-400"
              >
                {error}
              </div>
            )}
            <Input
              id="username"
              label="Username"
              type="text"
              autoComplete="username"
              required
              pattern="[a-z0-9_\-]{1,64}"
              title="Lowercase letters, digits, underscores and hyphens"
              value={username}
              onChange={(e) => setUsername(e.target.value)}
            />
            <Input
              id="display-name"
              label="Display name (optional)"
              type="text"
              autoComplete="name"
              maxLength={128}
              value={displayName}
              onChange={(e) => setDisplayName(e.target.value)}
            />
            <Input
              id="email"
              label="Email (optional)"
              type="email"
              autoComplete="email"
              value={email}
              onChange={(e) => setEmail(e.target.value)}
            />
            <Input
              id="password"
              label="Password"
              type="password"
              autoComplete="new-password"
              required
              value={password}
              onChange={(e) => setPassword(e.target.value)}
            />
            <Input
              id="password-confirmation"
              label="Password again"
              type="password"
              autoComplete="new-password"
              required
              value={confirmation}
              onChange={(e) => setConfirmation(e.target.value)}
            />
            <Button type="submit" className="w-full" disabled={isSubmitting}>
              {isSubmitting ? <Spinner className="mr-2 h-4 w-4" /> : null}
              Create the account
            </Button>
          </form>
        )}
      </div>
    </div>
  );
}
