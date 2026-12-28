declare global {
  interface Window {
    __BURST_ENV__?: Record<string, string>;
  }
}

/**
 * A runtime setting from /env.js, which Burst or the image's entrypoint
 * writes; in dev mode, Vite's `VITE_<key>` variable. Empty is unset.
 */
export function runtimeEnv(key: string): string | undefined {
  const val = window.__BURST_ENV__?.[key] ?? import.meta.env[`VITE_${key}`];
  return val || undefined;
}
