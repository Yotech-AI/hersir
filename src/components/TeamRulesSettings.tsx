import { useEffect, useState } from "react";
import { setTeamRules, teamRules } from "../api";
import type { TeamRules } from "../types";
import { Field, FieldControls, FormSection } from "./Form";
import { rulesCount, rulesTooLong, TEAM_RULES_TEXT, tidyRules } from "../lib/teamRules";

/** Settings → Team (HT-113): each team's rules in one text box with its character count, saved with its own button. Over 3,000
 *  characters Save is refused with the reason, as the backend refuses it. With one team its box is "Team rules"; with more,
 *  each has its team's name. */
export function TeamRulesSettings({ say }: { say: (ok: boolean, text: string) => void }) {
  const [teams, setTeams] = useState<TeamRules[] | null>(null);
  const [drafts, setDrafts] = useState<Record<string, string>>({});
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [saving, setSaving] = useState<string | null>(null);
  useEffect(() => { teamRules().then((ts) => setTeams(ts ?? [])).catch((e) => { setTeams([]); say(false, String(e)); }); }, [say]);
  if (!teams) return <FormSection title="Team rules" text={TEAM_RULES_TEXT}><span className="faint">Loading…</span></FormSection>;
  const text = (t: TeamRules) => drafts[t.teamId] ?? t.text;
  const save = async (t: TeamRules) => {
    const value = text(t);
    const why = rulesTooLong(value);
    if (why) { setErrors({ ...errors, [t.teamId]: why }); say(false, why); return; }
    setSaving(t.teamId);
    try {
      const saved = await setTeamRules(t.teamId, value);
      setTeams(teams.map((x) => (x.teamId === t.teamId ? saved ?? { ...x, text: tidyRules(value) } : x)));
      setDrafts((d) => { const { [t.teamId]: _, ...rest } = d; return rest; });
      setErrors((e) => { const { [t.teamId]: _, ...rest } = e; return rest; });
      say(true, teams.length > 1 ? `Team rules of ${t.teamName} saved.` : "Team rules saved.");
    } catch (e) {
      const msg = String(e);
      setErrors({ ...errors, [t.teamId]: msg });
      say(false, msg);
    } finally { setSaving(null); }
  };
  return (
    <FormSection title="Team rules" text={TEAM_RULES_TEXT}>
      {teams.length === 0 && <span className="faint">No teams yet.</span>}
      {teams.map((t) => {
        const value = text(t);
        const over = rulesTooLong(value);
        const changed = tidyRules(value) !== t.text;
        return (
          <Field key={t.teamId} label={teams.length > 1 ? t.teamName : "Team rules"} htmlFor={`tr-${t.teamId}`} wide
            hint={rulesCount(value)} error={over ?? errors[t.teamId] ?? null} keepHint>
            <FieldControls>
              <textarea id={`tr-${t.teamId}`} className="textarea mono" rows={12} value={value} data-team-rules={t.teamId}
                onChange={(e) => { setDrafts({ ...drafts, [t.teamId]: e.target.value }); setErrors((x) => { const { [t.teamId]: _, ...rest } = x; return rest; }); }}
                placeholder="1. New cards go to To do." />
              <button className="btn" disabled={!changed || saving === t.teamId} onClick={() => save(t)}>
                {saving === t.teamId ? "Saving…" : "Save team rules"}</button>
            </FieldControls>
          </Field>
        );
      })}
    </FormSection>
  );
}
