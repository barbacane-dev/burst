import { useEffect, useState, type FormEvent } from "react";
import { Link, useNavigate } from "react-router-dom";
import { MessageSquare } from "lucide-react";
import { useAuth } from "../lib/auth/use-auth";
import { ApiError } from "../lib/api/client";
import { bootstrap, isBootstrapAvailable } from "../lib/auth/local";
import { Button } from "../components/ui/button";
import { Input } from "../components/ui/input";
import { Spinner } from "../components/ui/spinner";

const MIN_PASSWORD_LENGTH = 12;

/**
 * First-run setup: creates the instance's first admin, with the setup token
 * Burst logged at start or the one its configuration sets.
 */
export function SetupPage() {
  const { startLocalSession } = useAuth();
  const navigate = useNavigate();

  const [setupToken, setSetupToken] = useState("");
  const [username, setUsername] = useState("");
  const [displayName, setDisplayName] = useState("");
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [confirmation, setConfirmation] = useState("");
  const [error, setError] = useState("");
  const [taken, setTaken] = useState(false);
  const [isSubmitting, setIsSubmitting] = useState(false);

  // Once the instance has a user, there is nothing to set up.
  useEffect(() => {
    let cancelled = false;
    isBootstrapAvailable()
      .then((available) => {
        if (!available && !cancelled) navigate("/login", { replace: true });
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [navigate]);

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
      const tokens = await bootstrap({
        setupToken: setupToken.trim(),
        username,
        password,
        displayName: displayName || undefined,
        email: email || undefined,
      });
      await startLocalSession(tokens);
      navigate("/", { replace: true });
    } catch (err) {
      if (err instanceof ApiError && err.problem.status === 401) {
        setError("The setup token does not match the one Burst logged or was configured with.");
      } else if (err instanceof ApiError && err.problem.status === 409) {
        setTaken(true);
        setError("This instance already has users.");
      } else if (err instanceof ApiError) {
        setError(err.problem.detail ?? err.problem.title);
      } else {
        setError("The first admin could not be created.");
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
            Set up Burst
          </h1>
          <p className="mt-2 text-sm text-gray-500 dark:text-gray-400">
            Create the first admin. Burst logs the setup token at start, unless its
            configuration sets one.
          </p>
        </div>

        <form onSubmit={handleSubmit} className="space-y-4">
          {error && (
            <div
              role="alert"
              className="rounded-md bg-red-50 p-3 text-sm text-red-700 dark:bg-red-900/30 dark:text-red-400"
            >
              {error}
              {taken && (
                <>
                  {" "}
                  <Link to="/login" className="font-medium underline">
                    Sign in
                  </Link>
                </>
              )}
            </div>
          )}

          <Input
            id="setup-token"
            label="Setup token"
            type="password"
            autoComplete="off"
            required
            value={setupToken}
            onChange={(e) => setSetupToken(e.target.value)}
            placeholder="burst_st_…"
          />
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
            placeholder="alice"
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
            Create the admin
          </Button>
        </form>
      </div>
    </div>
  );
}
