import { useEffect, useState } from "react";
import { memoryEnabled, setMemoryEnabled } from "../api";
import { Field } from "./Form";

/** Settings → Runs → Memory (GA-19): memory for every agent's runs and the Team Lead's chat and board checks, on unless
 * switched off. Saved at once. HT-49: it decides for every agent; the agent form has no switch of its own any more. */
export function MemorySetting({ say }: { say: (ok: boolean, text: string) => void }) {
  const [on, setOn] = useState<boolean | null>(null);
  useEffect(() => { memoryEnabled().then(setOn).catch(() => setOn(true)); }, []);
  const flip = (next: boolean) => {
    setOn(next);
    setMemoryEnabled(next).catch((e) => { setOn(!next); say(false, String(e)); });
  };
  return (
    <Field label="Memory" hint={on === false
      ? "Off for every agent: no notes in runs and chat, and nothing learned is kept."
      : "On for every agent: runs and the Chief's chat get their notes."}>
      <label className="check"><input type="checkbox" checked={on !== false} disabled={on === null} onChange={(e) => flip(e.target.checked)} />Use memory</label>
    </Field>
  );
}
