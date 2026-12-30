import { useMemo } from "react";
import { useQuery } from "@tanstack/react-query";
import { listUsers } from "../api/users";
import type { PaginatedResponse, User } from "../api/types";

/**
 * The user list, with lookups by user ID: display names, and the pictures of
 * those who have one.
 */
export function useUsersById(): {
  usersById: Map<string, string>;
  picturesById: Map<string, string>;
  users: User[];
} {
  const { data } = useQuery<PaginatedResponse<User>>({
    queryKey: ["users"],
    queryFn: () => listUsers(),
    staleTime: 60_000,
  });

  const users = data?.items;

  const usersById = useMemo(
    () => new Map((users ?? []).map((u) => [u.id, u.displayName])),
    [users],
  );

  const picturesById = useMemo(
    () => new Map((users ?? []).flatMap((u) => (u.avatarUrl ? [[u.id, u.avatarUrl] as const] : []))),
    [users],
  );

  return { usersById, picturesById, users: users ?? [] };
}
