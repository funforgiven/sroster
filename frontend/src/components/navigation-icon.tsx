import type { LucideIcon } from "lucide-react";

export type NavigationTone = "mint" | "gold" | "sky" | "lilac";

export function NavigationIcon({ icon: Icon, tone = "mint" }: {
  icon: LucideIcon;
  tone?: NavigationTone;
}) {
  return (
    <span className="navigation-icon" data-tone={tone} aria-hidden="true">
      <Icon size={16} focusable="false" />
    </span>
  );
}
