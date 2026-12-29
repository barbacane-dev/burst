/**
 * Renews the access token after a 401, so the request can be sent again.
 * The auth provider sets it while a Burst session is active; it resolves to
 * whether a new token is in place.
 */
type Refresher = () => Promise<boolean>;

let refresher: Refresher | null = null;

export function setRefresher(fn: Refresher | null): void {
  refresher = fn;
}

export function getRefresher(): Refresher | null {
  return refresher;
}
