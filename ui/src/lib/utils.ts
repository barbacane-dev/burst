import { clsx, type ClassValue } from "clsx";
import { twMerge } from "tailwind-merge";

export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}

/**
 * `run` at most once every `ms` milliseconds: the first call runs at once,
 * and calls during the wait run once when it ends, so the last one counts.
 */
export function throttle(run: () => void, ms: number): () => void {
  let waiting = false;
  let pending = false;
  const fire = () => {
    waiting = true;
    run();
    setTimeout(() => {
      waiting = false;
      if (pending) {
        pending = false;
        fire();
      }
    }, ms);
  };
  return () => {
    if (waiting) pending = true;
    else fire();
  };
}
