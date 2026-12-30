import { useEffect } from "react";
import { useSearchParams } from "react-router-dom";

/**
 * Opens the thread `?thread=msg_…` names, as a clicked notification links to
 * a reply, then drops the parameter so closing the thread sticks.
 */
export function useThreadParam(open: (messageId: string) => void) {
  const [searchParams, setSearchParams] = useSearchParams();
  const thread = searchParams.get("thread");
  useEffect(() => {
    if (!thread) return;
    open(thread);
    setSearchParams({}, { replace: true });
  }, [thread, open, setSearchParams]);
}
