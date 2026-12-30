import { useState } from "react";
import { cn } from "../../lib/utils";
import { pictureSrc } from "../../lib/avatar";

interface AvatarProps {
  src?: string;
  name: string;
  size?: "sm" | "md" | "lg" | "xl";
  className?: string;
}

export function Avatar({ src, name, size = "md", className }: AvatarProps) {
  // A picture that does not load gives way to the initials.
  const [failed, setFailed] = useState<string | null>(null);
  const initials = name
    .split(" ")
    .map((n) => n[0])
    .join("")
    .toUpperCase()
    .slice(0, 2);

  const sizeClasses = {
    sm: "h-6 w-6 text-xs",
    md: "h-8 w-8 text-sm",
    lg: "h-10 w-10 text-base",
    xl: "h-16 w-16 text-xl",
  };

  if (src && failed !== src) {
    return (
      <img
        src={pictureSrc(src)}
        alt={name}
        onError={() => setFailed(src)}
        className={cn(
          "rounded-full object-cover",
          sizeClasses[size],
          className,
        )}
      />
    );
  }

  return (
    <div
      className={cn(
        "inline-flex items-center justify-center rounded-full bg-indigo-100 font-medium text-indigo-700 dark:bg-indigo-900 dark:text-indigo-300",
        sizeClasses[size],
        className,
      )}
    >
      {initials}
    </div>
  );
}
