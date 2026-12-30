import { apiFetch, apiFetchAll } from "./client";
import type { PaginatedResponse } from "./types";

export interface AdminUser {
  id: string;
  username: string;
  displayName: string;
  email?: string;
  role: string;
  isBot: boolean;
  deactivatedAt?: string;
  createdAt: string;
}

export interface AdminChannel {
  id: string;
  kind: string;
  name?: string;
  slug?: string;
  topic?: string;
  isArchived: boolean;
  isReadonly: boolean;
  createdAt: string;
}

export interface AuditLogEntry {
  id: string;
  userId?: string;
  action: string;
  targetType: string;
  targetId: string;
  metadata?: Record<string, unknown>;
  createdAt: string;
}

export async function listAdminUsers(): Promise<PaginatedResponse<AdminUser>> {
  return apiFetchAll<AdminUser>("/admin/users");
}

export async function updateAdminUser(
  userId: string,
  body: { role?: string; deactivated?: boolean },
): Promise<AdminUser> {
  return apiFetch<AdminUser>(`/admin/users/${userId}`, {
    method: "PATCH",
    body: JSON.stringify(body),
  });
}

/** The roles an admin gives an account: any. */
export const USER_ROLES = ["admin", "integrator", "moderator", "member", "guest"] as const;

export interface CreateUserRequest {
  username: string;
  password: string;
  role: string;
  displayName?: string;
  email?: string;
}

/** Creates a Burst account with a password. */
export async function createAdminUser(body: CreateUserRequest): Promise<AdminUser> {
  return apiFetch<AdminUser>("/admin/users", {
    method: "POST",
    body: JSON.stringify(body),
  });
}

/** Gives a Burst account a new password and ends its sessions. */
export async function resetUserPassword(userId: string, password: string): Promise<void> {
  return apiFetch<void>(`/admin/users/${userId}/password`, {
    method: "PUT",
    body: JSON.stringify({ password }),
  });
}

export async function listAdminChannels(): Promise<PaginatedResponse<AdminChannel>> {
  return apiFetchAll<AdminChannel>("/admin/channels");
}

export async function updateAdminChannel(
  channelId: string,
  body: { isArchived?: boolean },
): Promise<AdminChannel> {
  return apiFetch<AdminChannel>(`/admin/channels/${channelId}`, {
    method: "PATCH",
    body: JSON.stringify(body),
  });
}

export async function deleteAdminChannel(channelId: string): Promise<void> {
  await apiFetch<void>(`/admin/channels/${channelId}`, {
    method: "DELETE",
  });
}

export async function listAuditLog(
  cursor?: string,
  targetType?: string,
): Promise<PaginatedResponse<AuditLogEntry>> {
  const params = new URLSearchParams();
  if (cursor) params.set("cursor", cursor);
  if (targetType) params.set("targetType", targetType);
  const query = params.toString();
  return apiFetch<PaginatedResponse<AuditLogEntry>>(`/admin/audit-log${query ? `?${query}` : ""}`);
}
