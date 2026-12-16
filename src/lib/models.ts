// The model and effort pickers in the agent form: Claude Code's own list (claude_models), matched by alias or
// full id, so a name like "opus 5.5" that Claude Code doesn't know is caught before a run fails on it.
// HT-102: Codex's list too, from its app server, each model with its own effort levels (`effortsFor`).
import type { CliKind, ModelOption } from "../types";
import { EFFORTS_BY_KIND } from "./clis";

/** Claude Code's effort levels, lowest first. */
export const EFFORTS = ["low", "medium", "high", "xhigh", "max"];

/** The offered model a saved value means; empty means Claude Code's default. */
export function findModel(value: string | null | undefined, models: ModelOption[] | null): ModelOption | undefined {
  const v = (value ?? "").trim().toLowerCase() || "default";
  return (models ?? []).find((m) => m.value.toLowerCase() === v || (m.resolvedModel ?? "").toLowerCase() === v);
}

/** The effort levels the model takes (all of them when we can't tell). */
export function effortChoices(value: string | null | undefined, models: ModelOption[] | null): string[] {
  const m = models ? findModel(value, models) : undefined;
  return m ? m.effortLevels : EFFORTS;
}

/** HT-102: whether Hersir lists that kind of CLI's models (claude_models): Claude Code's, and Codex's from its app server. */
export const listsModels = (kind: CliKind) => kind === "claude_code" || kind === "codex";

/** The effort levels a line on that kind of CLI may pick for `model`: on Claude Code the model's own (`effortChoices`); HT-102:
 *  on Codex the picked model's own as Codex lists them (its default model's, listed first, when none is picked or the name
 *  isn't listed), its usual levels until the list is in or when it couldn't be asked; on another kind its fixed list. The
 *  pill under the chat's text box, Settings → Defaults and the agent form offer these. */
export function effortsFor(kind: CliKind, model: string | null | undefined, models: ModelOption[] | null): string[] {
  if (kind === "claude_code") return effortChoices(model, models);
  if (kind === "codex" && models && models.length > 0) return (findModel(model, models) ?? models[0]).effortLevels;
  return EFFORTS_BY_KIND[kind];
}

/** One line under the picker: the model's description, or why a saved name won't work. */
export function modelHint(value: string | null | undefined, models: ModelOption[] | null): string {
  if (!models) return "Empty: Claude Code's default";
  const m = findModel(value, models);
  return m ? m.description : `Claude Code doesn't offer “${value}”: its runs will fail. Pick a model from the list.`;
}
