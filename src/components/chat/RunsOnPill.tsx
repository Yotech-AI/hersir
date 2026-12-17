// HT-65: the pill with what the chat runs on: the CLI's letter, then the model and effort in words ("C Opus 5.5 · High")
// and a caret. HT-97: it sits under the chat's text box, small and on the right of the row with the @ hint (Composer).
// It opens a popover upward over the chat, towards the left so the window's right edge doesn't cut it off: a rail of the
// coding CLIs on the left (HT-106: one that isn't a choice greyed, its title says why, and picked in the rail it says why in
// place of its models: `chatReason`, from `loadChatClis`), the picked CLI's models in the
// middle (a search, the first four, then Show more) and Reasoning on the right (the efforts that CLI takes for the
// model), the current ones ticked. HT-106: a CLI that lists no models (or whose list couldn't be asked) gets a text box for the
// model, as Settings → Defaults has, and Enter or Use saves it. A pick saves at once (`onPick`). Up and down move, Enter picks, Esc or a click outside
// closes. HT-59 puts the same pill beside it for the Coordinators (`who` "Coordinators", before the line: "Coordinators ·
// C Opus 5.5 · Max"; `value` null when theirs differ: "Coordinators · mixed", and its title says how many run on which,
// from `counts`). HT-71: a Coordinator's own pill has a first choice above the rest: "Default · Opus 5.5 · Max"
// (`byDefault`, the coordinators line), which puts that Coordinator back on Default.
// HT-23: a project's pill, for a project named with @ in the text box (`who` its name): its first choice is "Back to the
// project's default" (`byDefault` with its own `label` and `title`), and a pick that differs from that default
// (`changed`) puts the pill in the accent colour, ending with "this request".
// HT-123: the Chief chat has one trigger, "Chief · Opus 5.5", whose panel has a row per line with its switches
// (RunsOnPanel.tsx); this pill stays for the board's text box and a Coordinator's own conversation.
import { useEffect, useRef, useState } from "react";
import { Check, ChevronDown, Search } from "lucide-react";
import { CLAUDE_CODE, KIND_LABEL } from "../../lib/clis";
import { useModels } from "../../lib/modelList";
import {
  cliOf, countsTitle, defaultEffort, effortsFor, FIRST_MODELS, isModel, kindIn, listsModels, matchModels, modelName, optionName, pickEffort, pickModel, pillText, pillTitle,
  railTitle, startsFolded,
} from "../../lib/runsOnPill";
import { cliLetter, effortLabel } from "../../lib/statusBar";
import { THIS_REQUEST } from "../../lib/projectPicks";
import type { ChatCli, ModelOption, RunsOn } from "../../types";

type Props = {
  who: string; value: RunsOn | null; clis: ChatCli[]; onPick: (r: RunsOn) => Promise<void>;
  /** HT-59: how many run on each line, for the title while `value` is null ("mixed"). */
  counts?: { line: RunsOn; n: number }[];
  /** HT-71: whose line it is, when `who` doesn't show it: a Coordinator's own pill ("HT Coordinator"), for its title and
   *  `data-who`. */
  name?: string;
  /** HT-71: the first choice, "Default · <line>": `line` the default line, `on` whether it runs on Default now, `pick` puts
   *  it back on Default. */
  byDefault?: ByDefault;
  /** HT-23: the pick differs from the default: the accent colour, and "this request" at the end. */
  changed?: boolean;
  /** HT-23: the pill's own title (a project's pill: the pick is for this request's cards); else pillTitle's. */
  title?: string;
};

/** HT-71: the first choice. HT-23: `label` its words (else "Default · <line>"), `title` its tooltip. */
type ByDefault = { line: RunsOn; on: boolean; pick: () => Promise<void>; label?: string; title?: string };

/** The kind of the CLI `id` (lib/runsOnPill's `kindIn`). */
const kindOf = (id: string, clis: ChatCli[]): ChatCli["kind"] => kindIn(id, clis);

export function RunsOnPill({ who, value, clis, onPick, counts, name, byDefault, changed = false, title: ownTitle }: Props) {
  const [open, setOpen] = useState(false);
  // a pick shows at once; the line the chat reads back replaces it
  const [picked, setPicked] = useState<RunsOn | null>(null);
  const said = value ? [value.cli, value.model ?? "", value.effort ?? ""].join("\n") : null;
  useEffect(() => setPicked(null), [said]);
  const line = picked ?? value;
  const cliId = line?.cli || CLAUDE_CODE;
  const kind = kindOf(cliId, clis);
  const models = useModels(cliId, listsModels(kind));
  const wrap = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (!open) return;
    const down = (e: MouseEvent) => { if (!wrap.current?.contains(e.target as Node)) setOpen(false); };
    window.addEventListener("mousedown", down);
    return () => window.removeEventListener("mousedown", down);
  }, [open]);
  const cli = cliOf(cliId, clis);
  const text = line ? pillText(line, models) : "mixed";
  const title = ownTitle ?? (!line && counts && counts.length > 1 ? countsTitle(counts, models, clis)
    : !who && name ? `What ${name} answers on. A change applies from the next message` : pillTitle(who));
  const close = () => { setOpen(false); button.current?.focus(); };
  const pick = async (r: RunsOn) => {
    setPicked(r);
    try {
      await onPick(r);
    } catch (e) {
      setPicked(null);
      throw e;
    }
  };
  const back = byDefault && {
    ...byDefault,
    pick: async () => {
      setPicked(byDefault.line);
      try {
        await byDefault.pick();
      } catch (e) {
        setPicked(null);
        throw e;
      }
    },
  };
  return (
    <div className={`runs-on-pill${changed ? " changed" : ""}`} data-who={who || name || "chief"} ref={wrap}>
      <button ref={button} type="button" className={`btn ghost runs-on-pill-btn${open ? " on" : ""}`} title={title}
        aria-haspopup="dialog" aria-expanded={open}
        aria-label={`${who ? `${who}: ` : ""}${line ? `${cli?.name ?? KIND_LABEL[kind]}, ${text}` : text}${changed ? `, ${THIS_REQUEST}` : ""}`}
        onClick={() => setOpen((o) => !o)}>
        {who && <span className="runs-on-pill-who">{who} ·</span>}
        {line && <span className="sb-cli" aria-hidden>{cliLetter(kind, cli?.name)}</span>}
        <span className="runs-on-pill-text">{text}</span>
        {changed && <span className="runs-on-pill-once">{THIS_REQUEST}</span>}
        <ChevronDown className="icon sm" aria-hidden />
      </button>
      {open && <RunsOnPopover value={line} clis={clis} onPick={pick} onClose={close} byDefault={back || undefined} />}
    </div>
  );
}

/** The buttons Up and Down move between: the enabled ones of the list `el` is in. */
function stepIn(el: HTMLElement, by: number): boolean {
  const list = el.closest<HTMLElement>("[data-nav]");
  if (!list) return false;
  const items = [...list.querySelectorAll<HTMLElement>("[data-nav-item]:not(:disabled)")];
  const at = items.indexOf(el);
  const next = items[at < 0 ? (by > 0 ? 0 : items.length - 1) : at + by];
  if (!next) return false;
  next.focus();
  return true;
}

function RunsOnPopover({ value, clis, onPick, onClose, byDefault }: {
  value: RunsOn | null; clis: ChatCli[]; onPick: (r: RunsOn) => Promise<void>; onClose: () => void; byDefault?: ByDefault;
}) {
  const usable = clis.filter((c) => !c.problem);
  const [rail, setRail] = useState(() => value?.cli || usable[0]?.id || CLAUDE_CODE);
  const kind = kindOf(rail, clis);
  const models = useModels(rail, listsModels(kind));
  // HT-106: the rail's CLI isn't a choice: why, in place of its models and efforts
  const railCli = cliOf(rail, clis);
  const why = railCli?.problem ?? null;
  // HT-106: no list of models (its kind lists none, or it couldn't be asked): the model is typed
  const typing = !why && (!listsModels(kind) || (!!models && models.length === 0));
  const savedOn = (id: string) => (value && (value.cli || CLAUDE_CODE) === id ? value.model ?? "" : "");
  const [query, setQuery] = useState("");
  const [folded, setFolded] = useState<boolean | null>(null);
  const [error, setError] = useState<string | null>(null);
  // HT-106: the model's text box (after the others, so their order stays)
  const [typed, setTyped] = useState(() => savedOn(rail));
  const search = useRef<HTMLInputElement>(null);
  const popRef = useRef<HTMLDivElement>(null);
  // the search (or the model's text box); a greyed CLI has neither, so its button in the rail
  useEffect(() => { (search.current ?? popRef.current?.querySelector<HTMLElement>(".rop-cli.on"))?.focus(); }, []);
  // the line's own CLI: its model and effort are ticked there only
  const here = !!value && (value.cli || CLAUDE_CODE) === rail;
  const current = here ? value?.model : undefined;
  const found = matchModels(models ?? [], query);
  const fold = !query.trim() && (folded ?? startsFolded(models ?? [], current));
  const shown = fold ? found.slice(0, FIRST_MODELS) : found;
  // the line's model on any CLI of its own kind (Claude Code accounts take the same models); HT-102: on another kind (Codex's
  // rail for a line on Claude Code) that CLI's own default
  const model = kindOf(value?.cli || CLAUDE_CODE, clis) === kind ? value?.model ?? null : null;
  const efforts = effortsFor(kind, model, models);
  const save = (r: RunsOn, then?: () => void) => {
    setError(null);
    onPick(r).then(() => then?.()).catch((e) => setError(String(e)));
  };
  // HT-71: the default line in words, by its own CLI's models when that is the one shown
  const defaultModels = useModels(byDefault?.line.cli || CLAUDE_CODE, !!byDefault && listsModels(kindOf(byDefault.line.cli || CLAUDE_CODE, clis)));
  const pickOne = (m: ModelOption) => {
    const id = m.value === "default" ? null : m.value;
    save(pickModel(value, rail, id, effortsFor(kind, id, models)));
  };
  // HT-106: the typed model (empty: the CLI's own default); with no effort to pick after it, the popover closes
  const typedModel = typed.trim() || null;
  const typedOn = here && (value?.model ?? null) === typedModel;
  const pickTyped = () => {
    const levels = effortsFor(kind, typedModel, models);
    save(pickModel(value, rail, typedModel, levels), levels.length === 0 ? onClose : undefined);
  };
  const onKey = (e: React.KeyboardEvent<HTMLDivElement>) => {
    const el = e.target as HTMLElement;
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      onClose();
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      const by = e.key === "ArrowDown" ? 1 : -1;
      if (el === search.current) {
        if (by > 0) document.querySelector<HTMLElement>(".runs-on-pop [data-nav=models] [data-nav-item]")?.focus();
      } else if (!stepIn(el, by) && by < 0 && el.closest("[data-nav=models]")) {
        search.current?.focus();
      }
      e.preventDefault();
    } else if (e.key === "Enter" && el === search.current) {
      e.preventDefault();
      if (typing) pickTyped();
      else if (shown[0]) pickOne(shown[0]);
    }
  };
  return (
    <div ref={popRef} className="pop up right runs-on-pop" role="dialog" aria-label="Model and effort" onKeyDown={onKey}>
      {byDefault && (
        <div className="rop-default">
          <button type="button" className="rop-opt" aria-pressed={byDefault.on} title={byDefault.title ?? "The coordinators line of Settings → Defaults"}
            onClick={() => { setError(null); byDefault.pick().then(onClose).catch((e) => setError(String(e))); }}>
            <span className="rop-name">{byDefault.label ?? `Default · ${pillText(byDefault.line, defaultModels)}`}</span>
            {byDefault.on && <Check className="icon sm check" aria-hidden />}
          </button>
        </div>
      )}
      <div className="rop-rail" role="group" aria-label="Coding CLIs" data-nav="rail">
        {clis.map((c) => (
          <button key={c.id} type="button" data-nav-item className={`rop-cli${c.id === rail ? " on" : ""}${c.problem ? " off" : ""}`}
            aria-disabled={c.problem ? true : undefined} title={railTitle(c)} aria-label={railTitle(c)} aria-pressed={c.id === rail}
            onClick={() => { setRail(c.id); setQuery(""); setFolded(null); setTyped(savedOn(c.id)); }}>
            <span className="sb-cli" aria-hidden>{cliLetter(c.kind, c.name)}</span>
          </button>
        ))}
      </div>
      <div className="rop-models">
        {why ? (
          <div className="rop-list" role="group" aria-label="Models">
            <div className="rop-note rop-why">{railTitle(railCli!)}</div>
          </div>
        ) : typing ? (<>
          <label className="rop-search rop-typed">
            <input ref={search} className="input" type="text" value={typed} placeholder={`${KIND_LABEL[kind]}'s default`} aria-label="Model"
              onChange={(e) => setTyped(e.target.value)} />
          </label>
          <div className="rop-list" role="group" aria-label="Models" data-nav="models">
            <div className="rop-note">{railCli?.name ?? KIND_LABEL[kind]} lists no models: type one, or leave it empty for its default.</div>
            <button type="button" data-nav-item className="rop-opt" aria-pressed={typedOn} onClick={pickTyped}>
              <span className="rop-name">{typedModel ? `Use ${typedModel}` : `Use ${KIND_LABEL[kind]}'s default`}</span>
              {typedOn && <Check className="icon sm check" aria-hidden />}
            </button>
          </div>
        </>) : (<>
          <label className="rop-search">
            <Search className="icon sm" aria-hidden />
            <input ref={search} className="input" type="text" value={query} placeholder="Search models…" aria-label="Search models"
              onChange={(e) => setQuery(e.target.value)} />
          </label>
          <div className="rop-list" role="group" aria-label="Models" data-nav="models">
            {!models && <div className="rop-note">Asking for its models…</div>}
            {models && models.length > 0 && found.length === 0 && <div className="rop-note">No model matches.</div>}
            {shown.map((m) => {
              const on = here && isModel(m, current, models ?? []);
              return (
                <button key={m.value} type="button" data-nav-item className="rop-opt" aria-pressed={on} title={m.description || undefined}
                  onClick={() => pickOne(m)}>
                  <span className="rop-name">{optionName(m)}</span>
                  {on && <Check className="icon sm check" aria-hidden />}
                </button>
              );
            })}
            {fold && found.length > FIRST_MODELS && (
              <button type="button" data-nav-item className="rop-opt rop-more" onClick={() => setFolded(false)}>Show more</button>
            )}
          </div>
        </>)}
      </div>
      <div className="rop-effort">
        <div className="rop-head">
          <span className="rop-title">Reasoning</span>
          <span className="rop-model">{modelName(model, models)}</span>
        </div>
        <div className="rop-list" role="group" aria-label="Reasoning" data-nav="efforts">
          {!why && efforts.length === 0 && <div className="rop-note">This model takes no effort level.</div>}
          {!why && efforts.length > 0 && [null, ...efforts].map((l) => {
            const on = here && (value?.effort ?? null) === l;
            return (
              <button key={l ?? ""} type="button" data-nav-item className="rop-opt" aria-pressed={on}
                onClick={() => save({ ...pickEffort(value, rail, l), model }, onClose)}>
                <span className="rop-name">{l ? effortLabel(l) : defaultEffort(kind)}</span>
                {on && <Check className="icon sm check" aria-hidden />}
              </button>
            );
          })}
        </div>
      </div>
      {error && <div className="rop-error" role="alert">{error}</div>}
    </div>
  );
}
