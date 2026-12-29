import { useQuery } from "@tanstack/react-query";
import { getLimits } from "../api/limits";
import type { Limits } from "../api/types";
import { DEFAULT_LIMITS } from "../constants";

/** The server's limits on a message's attachments; Burst's defaults until they load. */
export function useLimits(): Limits {
  const { data } = useQuery({
    queryKey: ["limits"],
    queryFn: getLimits,
    staleTime: Infinity,
  });
  return data ?? DEFAULT_LIMITS;
}
