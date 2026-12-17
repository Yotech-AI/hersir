// A Claude Code account's model list (claude_models), asked once per window and shared by Settings → Defaults and the
// pill under the chat's text box (HT-65). HT-102: a Codex account's too, from its app server (the pill asks for it). Other
// kinds of CLI have no list.
import { useEffect, useState } from "react";
import { claudeModels } from "../api";
import type { ModelOption } from "../types";
import { CLAUDE_CODE } from "./clis";

const MODELS = new Map<string, Promise<ModelOption[]>>();

/** Claude Code's model list for the account `cliId`, asked once per window (again after a failed ask). */
export function modelsOf(cliId: string): Promise<ModelOption[]> {
  let p = MODELS.get(cliId);
  if (!p) {
    p = claudeModels(false, cliId === CLAUDE_CODE ? null : cliId);
    p.catch(() => MODELS.delete(cliId));
    MODELS.set(cliId, p);
  }
  return p;
}

/** The account's model list on a Claude Code account; null while it is asked, or on another kind of CLI; empty when it
 *  couldn't be asked. */
export function useModels(cliId: string, claude: boolean): ModelOption[] | null {
  const [models, setModels] = useState<ModelOption[] | null>(null);
  useEffect(() => {
    setModels(null);
    if (!claude) return;
    let on = true;
    modelsOf(cliId).then((m) => { if (on) setModels(m); }).catch(() => { if (on) setModels([]); });
    return () => { on = false; };
  }, [cliId, claude]);
  return models;
}
