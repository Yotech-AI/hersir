// A QR code drawn as an SVG (GA-328): dark modules on white in both themes, so a phone's camera reads it (GA-317's design,
// decision 8: 200px of code in a 216px white square with radius 6). Its quiet zone is the white square's margin.
import { useMemo } from "react";
import { qrModules } from "../lib/qr";

export function QrCode({ text, label }: { text: string; label: string }) {
  const mods = useMemo(() => qrModules(text), [text]);
  if (!mods) return null;
  const n = mods.length;
  let d = "";
  mods.forEach((row, y) => row.forEach((dark, x) => { if (dark) d += `M${x} ${y}h1v1h-1z`; }));
  return (
    <span className="qr" role="img" aria-label={label} data-qr={text}>
      <svg viewBox={`0 0 ${n} ${n}`} width={200} height={200} shapeRendering="crispEdges" aria-hidden="true"><path d={d} fill="#000" /></svg>
    </span>
  );
}
