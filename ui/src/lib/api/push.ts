import { apiFetch } from "./client";
import type { PaginatedResponse } from "./types";

/** A browser that receives the signed-in member's pushes. */
export interface PushDevice {
  id: string;
  device: string;
  createdAt: string;
}

export interface PushSubscriptionInput {
  endpoint: string;
  keys: { p256dh: string; auth: string };
  device: string;
  origin: string;
}

/** The key browsers subscribe with. 404 when the instance has push off. */
export async function getPushKey(): Promise<string> {
  const { publicKey } = await apiFetch<{ publicKey: string }>("/push/key");
  return publicKey;
}

export async function listPushDevices(): Promise<PushDevice[]> {
  const { items } = await apiFetch<PaginatedResponse<PushDevice>>("/users/me/push-subscriptions");
  return items;
}

export async function addPushDevice(subscription: PushSubscriptionInput): Promise<PushDevice> {
  return apiFetch<PushDevice>("/users/me/push-subscriptions", {
    method: "POST",
    body: JSON.stringify(subscription),
  });
}

export async function removePushDevice(id: string): Promise<void> {
  return apiFetch<void>(`/users/me/push-subscriptions/${encodeURIComponent(id)}`, {
    method: "DELETE",
  });
}
