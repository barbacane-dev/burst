import { apiFetch } from "./client";
import type { Limits } from "./types";

export async function getLimits(): Promise<Limits> {
  return apiFetch<Limits>("/limits");
}
