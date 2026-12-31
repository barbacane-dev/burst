import { Link } from "react-router-dom";
import { ChevronLeft } from "lucide-react";

/** On a phone, where the channel list is a screen of its own: the way back to it. */
export function BackToChannels() {
  return (
    <Link
      to="/"
      aria-label="Back to channels"
      title="Back to channels"
      className="-ml-2 mr-1 shrink-0 rounded p-1.5 text-gray-500 hover:bg-gray-100 md:hidden dark:text-gray-400 dark:hover:bg-gray-800"
    >
      <ChevronLeft className="h-5 w-5" />
    </Link>
  );
}
