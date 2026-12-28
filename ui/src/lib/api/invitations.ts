import { apiFetch } from "./client";
import type { PaginatedResponse } from "./types";

/** The roles an invitation grants: any but admin. */
export const INVITATION_ROLES = ["member", "guest", "moderator", "integrator"] as const;

export interface Invitation {
  id: string;
  role: string;
  note?: string;
  createdBy?: string;
  createdAt: string;
  expiresAt: string;
}

/** A new invitation, with the token its link carries: shown only now. */
export interface CreatedInvitation extends Invitation {
  token: string;
}

export async function listInvitations(): Promise<PaginatedResponse<Invitation>> {
  return apiFetch<PaginatedResponse<Invitation>>("/admin/invitations");
}

export async function createInvitation(body: { role: string; note?: string }): Promise<CreatedInvitation> {
  return apiFetch<CreatedInvitation>("/admin/invitations", {
    method: "POST",
    body: JSON.stringify(body),
  });
}

export async function revokeInvitation(id: string): Promise<void> {
  return apiFetch<void>(`/admin/invitations/${id}`, { method: "DELETE" });
}

/** The link to send: the token follows `#`, so it never reaches a server. */
export function invitationLink(token: string, origin = window.location.origin): string {
  return `${origin}/invite#${token}`;
}
