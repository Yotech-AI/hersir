// The PWA's one icon set (HT-145; design/pwa-2/README.md, *Icons*): lucide's outline shapes (ISC licence,
// third_party/lucide), drawn at 16, 18, 20 or 22 px with one 1.5 px stroke at every size, so a 16 px chevron and a 22 px
// icon in a bar have the same line. 22 in the top bar; 20 in rows, on buttons and in the text box; 16 to 18 for chevrons,
// links out and alerts. Never filled, and no colour of their own: they take the text's colour around them (currentColor),
// so text in the bars and on buttons, text-3 for chevrons, on-accent on Send. Colour is in the status dots only.
//
// The size and the stroke are inline, so no stylesheet resizes the icon and thickens or thins its line. `icon` stays in its
// class for what the app's styles do with every icon (spin, paused while the app is away).
import type { LucideIcon } from "lucide-react";

export type IconSize = 16 | 18 | 20 | 22;

/** The stroke at every size, in px. */
export const STROKE = 1.5;

/** The stroke in the icon's own 24-unit box, so it draws STROKE px at `size`. */
export const strokeAt = (size: IconSize) => (STROKE * 24) / size;

/** `icon`: lucide's shape. `label`: what it says when nothing beside it does; without one it is hidden from screen readers. */
export function Icon({ icon: Shape, size = 20, className, label }: { icon: LucideIcon; size?: IconSize; className?: string; label?: string }) {
  // lucide hides an icon from screen readers only when it gets no aria- prop at all, also an undefined one
  const named = label ? { "aria-label": label, role: "img" } : {};
  return (
    <Shape size={size} strokeWidth={STROKE} absoluteStrokeWidth fill="none" color="currentColor"
      className={`icon pwa-icon${className ? ` ${className}` : ""}`} {...named}
      style={{ width: size, height: size, strokeWidth: strokeAt(size), fill: "none" }} />
  );
}
