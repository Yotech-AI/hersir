// HT-60: while a conversation doesn't follow its end and there is more below, a round button above its text box, centred:
// a click goes to the end, and the conversation follows again (useFollow's `away` and `jump`).
import { ArrowDown } from "lucide-react";

export function JumpToLatest({ onJump }: { onJump: () => void }) {
  return (
    <button type="button" className="btn icon-only jump-latest" aria-label="Jump to the latest" title="Jump to the latest" onClick={onJump}>
      <ArrowDown className="icon" />
    </button>
  );
}
