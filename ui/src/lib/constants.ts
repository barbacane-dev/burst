// ── WebSocket ────────────────────────────────────────────────────────────────
export const WS_HEARTBEAT_INTERVAL_MS = 20_000;

// ── File uploads ─────────────────────────────────────────────────────────────
/** Burst's default limits, used until `GET /api/limits` answers. */
export const DEFAULT_LIMITS = {
  maxFileSize: 20 * 1024 * 1024,
  maxFilesPerMessage: 10,
  maxMessageSize: 25 * 1024 * 1024,
} as const;
/** Room kept within the message limit for the text and the form's framing. */
export const MESSAGE_FORM_ALLOWANCE = 64 * 1024;

// ── Storage keys ─────────────────────────────────────────────────────────────
export const STORAGE_KEY_THEME = "burst-theme";
export const STORAGE_KEY_DENSITY = "burst-density";
export const STORAGE_KEY_ACCESS_TOKEN = "burst_access_token";
/** The id of this browser's push subscription, as the server named it. */
export const STORAGE_KEY_PUSH_SUBSCRIPTION = "burst_push_subscription";
