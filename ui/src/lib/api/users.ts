import { apiFetch, apiFetchAll } from "./client";
import type { DoNotDisturb, DoNotDisturbSchedule, PaginatedResponse, User } from "./types";

export async function listUsers(): Promise<PaginatedResponse<User>> {
  return apiFetchAll<User>("/users");
}

export async function getMe(): Promise<User> {
  return apiFetch<User>("/users/me");
}

export async function updateMe(body: {
  displayName?: string;
  email?: string;
}): Promise<User> {
  return apiFetch<User>("/users/me", {
    method: "PATCH",
    body: JSON.stringify(body),
  });
}

/**
 * Changes the password of the signed-in Burst account, which ends its other
 * sessions. A wrong current password answers 403.
 */
export async function changeMyPassword(currentPassword: string, newPassword: string): Promise<void> {
  return apiFetch<void>("/users/me/password", {
    method: "PUT",
    body: JSON.stringify({ currentPassword, newPassword }),
  });
}

/** Sets the signed-in user's picture: PNG, JPEG, GIF or WebP, at most 1 MiB. */
export async function setMyAvatar(picture: Blob): Promise<User> {
  return apiFetch<User>("/users/me/avatar", {
    method: "PUT",
    body: picture,
    headers: { "Content-Type": picture.type },
  });
}

/** Removes the picture the signed-in user uploaded. */
export async function removeMyAvatar(): Promise<User> {
  return apiFetch<User>("/users/me/avatar", { method: "DELETE" });
}

export interface StatusInput {
  text?: string;
  emoji?: string;
  /** RFC 3339; omit for a status with no end. */
  expiresAt?: string;
}

export async function setMyStatus(status: StatusInput): Promise<User> {
  return apiFetch<User>("/users/me/status", {
    method: "PUT",
    body: JSON.stringify(status),
  });
}

export async function clearMyStatus(): Promise<User> {
  return apiFetch<User>("/users/me/status", { method: "DELETE" });
}
export async function getMyDoNotDisturb(): Promise<DoNotDisturb> {
  return apiFetch<DoNotDisturb>("/users/me/do-not-disturb");
}

/** Replaces the whole setting: an omitted snooze or schedule is cleared. */
export async function setMyDoNotDisturb(setting: {
  snoozeUntil?: string;
  schedule?: DoNotDisturbSchedule;
}): Promise<DoNotDisturb> {
  return apiFetch<DoNotDisturb>("/users/me/do-not-disturb", {
    method: "PUT",
    body: JSON.stringify(setting),
  });
}
