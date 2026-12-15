import { useEffect, useState } from "react";
import { chatAgent, getAgent, updateAgent } from "../api";
import { HEARTBEAT_HINT, HEARTBEAT_LABEL, HEARTBEAT_OFF_HINT, heartbeatError, heartbeatInput, heartbeatText, NO_CHIEF_HINT, WATCH_HINT,
  WATCH_SWITCH } from "../lib/boardWatch";
import type { Member, Settings } from "../types";
import { Field } from "./Form";

/** Settings → Runs → the board watch (HT-49): the switch Coordinators watch their boards (HT-64's `watchBoards`, on by
 *  default), saved at once as Pause all agents is, and under it the Chief's heartbeat (HT-72: the Chief's
 *  `board_check_minutes`, 5 to 1440 minutes, empty for off), saved when the field is left or on Enter. The heartbeat can't
 *  be changed while the switch is off. */
export function BoardWatchSetting({ s, setS, save, say }: {
  s: Settings; setS: (s: Settings) => void; save: (next: Settings) => void; say: (ok: boolean, text: string) => void;
}) {
  const [chief, setChief] = useState<Member | null | undefined>(undefined);
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    chatAgent().then((m) => { setChief(m); setText(heartbeatText(m?.boardCheckMinutes)); }).catch(() => setChief(null));
  }, []);
  const error = heartbeatError(text);
  const saveHeartbeat = async () => {
    if (!chief || error || busy || text.trim() === heartbeatText(chief.boardCheckMinutes)) return;
    setBusy(true);
    try {
      // The Chief as saved now, so nothing else of it changes
      const now = await getAgent(chief.actorId);
      await updateAgent(chief.actorId, heartbeatInput(now, text));
      const minutes = text.trim() === "" ? null : Number(text.trim());
      setChief({ ...now, boardCheckMinutes: minutes });
      setText(heartbeatText(minutes));
      say(true, minutes ? `The Chief's heartbeat is every ${minutes} min.` : "The Chief's heartbeat is off.");
    } catch (e) {
      say(false, String(e));
    } finally { setBusy(false); }
  };
  const locked = !s.watchBoards || !chief || busy;
  return (<>
    <Field label="Board watch" hint={WATCH_HINT}>
      <label className="check"><input type="checkbox" checked={s.watchBoards}
        onChange={(e) => { const next = { ...s, watchBoards: e.target.checked }; setS(next); save(next); }} />{WATCH_SWITCH}</label>
    </Field>
    <Field label={HEARTBEAT_LABEL} htmlFor="s-heartbeat" error={error}
      hint={chief === null ? NO_CHIEF_HINT : !s.watchBoards ? HEARTBEAT_OFF_HINT : HEARTBEAT_HINT}>
      <div className="input-group">
        <span className="faint">Every</span>
        <input id="s-heartbeat" className="input" type="number" min={5} max={1440} step={1} style={{ width: 90 }} placeholder="Off"
          value={text} disabled={locked} onChange={(e) => setText(e.target.value)} onBlur={saveHeartbeat}
          onKeyDown={(e) => { if (e.key === "Enter") { e.preventDefault(); saveHeartbeat(); } }} />
        <span className="faint">min</span>
      </div>
    </Field>
  </>);
}
