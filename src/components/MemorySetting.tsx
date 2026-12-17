import { useEffect, useState } from "react";
import { memoryEnabled, setMemoryEnabled } from "../api";
import { Field } from "./Form";

/** Settings → Runs → Memory (GA-19): on unless switched off, saved at once. HT-49: the agent form has no switch of its own
 * any more. HT-91: Memory is the Chief's (HT-90), so the switch decides whether the Chief's chat gets its notes. */
export function MemorySetting({ say }: { say: (ok: boolean, text: string) => void }) {
  const [on, setOn] = useState<boolean | null>(null);
  useEffect(() => { memoryEnabled().then(setOn).catch(() => setOn(true)); }, []);
  const flip = (next: boolean) => {
    setOn(next);
    setMemoryEnabled(next).catch((e) => { setOn(!next); say(false, String(e)); });
  };
  return (
    <Field label="Memory" hint={on === false
      ? "Off: the Chief's chat gets no notes."
      : "The Chief's chat gets its notes from Memory."}>
      <label className="check"><input type="checkbox" checked={on !== false} disabled={on === null} onChange={(e) => flip(e.target.checked)} />Use memory</label>
    </Field>
  );
}
