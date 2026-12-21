import { apiFetch } from "./client";
import type { PaginatedResponse } from "./types";
import type { AdminUser } from "./admin";

export async function listBots(): Promise<PaginatedResponse<AdminUser>> {
  return apiFetch<PaginatedResponse<AdminUser>>("/admin/bots");
}

export async function createBot(body: {
  username: string;
  displayName: string;
}): Promise<AdminUser> {
  return apiFetch<AdminUser>("/admin/bots", {
    method: "POST",
    body: JSON.stringify(body),
  });
}

export async function updateBot(
  botId: string,
  body: { displayName?: string },
): Promise<AdminUser> {
  return apiFetch<AdminUser>(`/admin/bots/${botId}`, {
    method: "PATCH",
    body: JSON.stringify(body),
  });
}

export async function deleteBot(botId: string): Promise<void> {
  await apiFetch<void>(`/admin/bots/${botId}`, {
    method: "DELETE",
  });
}

/** An API key a bot authenticates with. Never the key itself. */
export interface ApiKey {
  id: string;
  botId: string;
  name: string;
  /** The key's first characters, to tell it from the bot's other keys. */
  prefix: string;
  createdAt: string;
  expiresAt?: string | null;
  lastUsedAt?: string | null;
}

/** A newly issued key: the only response that carries the key, in `secret`. */
export interface IssuedApiKey extends ApiKey {
  secret: string;
}

export async function listBotKeys(botId: string): Promise<PaginatedResponse<ApiKey>> {
  return apiFetch<PaginatedResponse<ApiKey>>(`/admin/bots/${botId}/keys`);
}

export async function createBotKey(
  botId: string,
  body: { name: string; expiresAt?: string },
): Promise<IssuedApiKey> {
  return apiFetch<IssuedApiKey>(`/admin/bots/${botId}/keys`, {
    method: "POST",
    body: JSON.stringify(body),
  });
}

export async function revokeBotKey(botId: string, keyId: string): Promise<void> {
  await apiFetch<void>(`/admin/bots/${botId}/keys/${keyId}`, {
    method: "DELETE",
  });
}
