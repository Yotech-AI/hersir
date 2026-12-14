import { OUTSIDE_ASK, OUTSIDE_ASK_TEXT, OUTSIDE_AUTO, OUTSIDE_AUTO_TEXT, OUTSIDE_LABEL } from "../lib/outside";

/** GA-418: the Chief's one switch in its agent form → Permissions (HT-20: the Tools section is gone), for all its tools
 * from outside Hersir (HT-18: no choice per source any more): After the Chief uses a tool from outside Hersir, Ask for my OK
 * (the default, also for an agent saved before) or Auto, as two radio buttons (arrow keys move between them), with what the
 * chosen one does under it, read out when it changes. Only in the form of an agent with Chat on. Saved with its CLI tools
 * (`CliTools.outsideAuto`). */
export function OutsideChoice({ auto, onChange }: { auto: boolean; onChange: (auto: boolean) => void }) {
  const text = "outside-auto-text";
  return (
    <div className="ma-trust ma-outside">
      <div className="ma-trust-choice" role="radiogroup" aria-label="After the Chief uses a tool from outside Hersir" aria-describedby={text}>
        <span className="ma-trust-label" aria-hidden="true">{OUTSIDE_LABEL}</span>
        <label className="check"><input type="radio" name="outside-auto" value="ask" checked={!auto} onChange={() => onChange(false)} /> {OUTSIDE_ASK}</label>
        <label className="check"><input type="radio" name="outside-auto" value="auto" checked={auto} onChange={() => onChange(true)} /> {OUTSIDE_AUTO}</label>
      </div>
      <div aria-live="polite"><span id={text} className={auto ? "warn" : "hint"}>{auto ? OUTSIDE_AUTO_TEXT : OUTSIDE_ASK_TEXT}</span></div>
    </div>
  );
}
