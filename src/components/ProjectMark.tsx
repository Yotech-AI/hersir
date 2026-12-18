import { siteIconSrc } from "../lib/projectSite";

/** HT-156: a project's mark: its website's icon (the kept data URL, `size` px square, rounded like the dot's spot) or,
 *  without one, its colour dot as the place drew it before (`dot`: the dot's class there, which sizes it; without a
 *  `color` the class's own colour). The icon is decoration beside the project's name, so it has no alt text. */
export function ProjectMark({ icon, color, size = 16, dot = "dot" }: {
  icon?: string | null; color?: string | null; size?: number; dot?: string;
}) {
  const src = siteIconSrc(icon);
  if (src) {
    return <img className="site-icon" src={src} alt="" width={size} height={size} draggable={false}
      style={{ width: size, height: size, borderRadius: size / 4 }} />;
  }
  return <span className={dot} style={color ? { background: color } : undefined} />;
}
