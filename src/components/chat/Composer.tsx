// The chat's text box, one component for the Chief chat (ChatThread) and a Coordinator's conversation (CoordinatorChat,
// HT-71), so both have the same box: HT-53's taller box, + for files or a link, HT-58's no scroll bar, HT-63's sending
// while it answers (Stop beside Send), HT-65's pill, HT-85's draft. The pills sit in the box's bottom row, between + and
// Stop and Send, as in Claude and T3 Code. What only one chat has comes in by props: the
// Chief chat's Coordinators' pill (`coordinators`), Ask the Chief's typed text (`takesAsked`), the words (`words`).
// What only a chat thread has (Stop, the queue's place) is behind props too, so a box with no thread on screen (HT-78:
// the board's, under the board and the list) can use it: without `onStop` there is no Stop. The board's box loads this
// module with import(): it holds the Markdown editor, which stays out of the start. HT-23: with `picks`, a pill per
// project named with @ (ProjectPills), first of the pills: a pick there goes with the message only. HT-123: with `runsOn`
// (the Chief chat's), one trigger in the pills' place instead (RunsOnPanel), handed the projects named and their picks.
import { useCallback, useEffect, useImperativeHandle, useMemo, useRef, useState, type ReactNode } from "react";
import { ArrowUp, AtSign, LoaderCircle, Paperclip, Plus, Square } from "lucide-react";
import { checkFiles, pasteClipboardImage } from "../../api";
import { addPaths, isUpload } from "../../lib/files";
import { clearDraft, onDraftCleared, readDraft, saveDraft, savedThisRun } from "../../lib/drafts";
import { clearTyped, peekTyped } from "../../lib/askChief";
import { namedProjects, picksToSend, type Picks } from "../../lib/projectPicks";
import type { RunsOn, RunsOnPick } from "../../types";
import { ProjectPills } from "./ProjectPills";
import type { RequestProjects } from "./RunsOnPanel";
import type { Pending } from "../../lib/usePending";
import { MarkdownEditor, type EditorHandle } from "../MarkdownEditor";
import { PendingFileList, pickFiles } from "../FileDrop";
import { Popover } from "../Popover";
import { BusyButton } from "../BusyButton";
import { usePhoneLayout } from "../phone/usePhone";
import { PhoneAttach } from "../phone/PhoneAttach";

/** Stop, Send now and Answer on <CLI>: each spins from its click until the chat shows what it did. */
export type ChatButtons = Pending<"stop" | "send" | `answer:${string}`>;

/** What the thread asks of the composer: it reads the text and the files to send, puts a suggestion in, adds files dropped
 *  on the Chat page, and empties it (and its draft) once sent. */
export type ComposerText = {
  text: () => string; files: () => string[]; set: (text: string) => void; add: (paths: string[]) => Promise<string[]>; clear: () => void;
  /** HT-23: the pills' picks for the projects the text still names, to send with it. */
  picks: () => RunsOnPick[];
  /** HT-149: puts a message back in the box as it was (its text and its files), when a send from the phone that emptied
   *  the box at once didn't go. */
  restore: (text: string, files: string[]) => void;
};

/** The box's words: its name for a screen reader, its placeholder (while it answers, and on a phone: HT-149, the phone's is
 *  the same while it answers, where the status line says it works), and Send's title while it answers. `send`: Send's own
 *  words, shown on it (T3 Code's Submit), when the box takes your answer. */
export type ComposerWords = { label: string; placeholder: string; working: string; phone: string; sendWorking: string; stop: string; send?: string };
/** Resume's title (`onResume`). */
const RESUME_TITLE = "Continue where it stopped";

/** The Chief chat's words. `on`: " on <computer>" on another computer's workspace (GA-328), else "". */
export const chiefWords = (on: string): ComposerWords => ({
  label: "Message the Chief", placeholder: `Ask the Chief${on}. @ names a project`, working: "Message the Chief. It reads it at its next step",
  phone: "Message the Chief", sendWorking: "Send: the Chief reads it at its next step", stop: "Stop the answer",
});

/** T3 Code's: while the sheet above the box holds an ask, what you type there is your own answer to it. */
export const answerWords = (chat: ComposerWords): ComposerWords => ({
  ...chat, label: "Type your own answer", placeholder: "Type your own answer, or pick one above", working: "Type your own answer, or pick one above",
  phone: "Type your own answer…", sendWorking: "Send answer", send: "Send answer",
});

/** HT-71: a Coordinator's words, by its name ("HT Coordinator"). */
export const coordinatorWords = (name: string): ComposerWords => ({
  label: `Message ${name}`, placeholder: `Write to ${name}`, working: `Message ${name}. It reads it at its next step`,
  phone: `Message ${name}`, sendWorking: `Send: ${name} reads it at its next step`, stop: `Stop ${name}'s answer`,
});

/** HT-85: how long typing waits before the draft is saved. */
const DRAFT_WAIT_MS = 300;

/** HT-85: what the box starts with when Ask the Chief (HT-14) typed `asked` and the box kept `kept`: `asked` on a line of its
 *  own above the draft (once: a draft that starts with that line already keeps it), and where the cursor goes, after it. */
function startText(asked: string | null, kept: string): { text: string; at: number | null } {
  if (asked === null || !kept) return { text: asked ?? kept, at: null };
  const text = kept.split("\n")[0]!.trimEnd() === asked.trimEnd() ? kept : `${asked}\n${kept}`;
  const end = text.indexOf("\n");
  return { text, at: end < 0 ? text.length : end };
}

// The check of files to add (a folder or a file over 1 GB refused with why; uploads on another computer's workspace) is in
// lib/fileCheck.ts, so the board's box (HT-78) has it before this module, with the editor, has loaded.
export { useFileCheck } from "../../lib/fileCheck";

/** The box: files added at the top, the text, and under it a row with + on the left and Send (Stop, and Send once there
 *  is text, while it answers) on the right, the pills just before them: the projects' (HT-23, with `picks`),
 *  `coordinators` (HT-59: the Coordinators' pill, the Chief chat only) and
 *  `picker` (HT-65: the box's own pill with the model and effort). The text being typed and the files added are the
 *  composer's own state, so a keystroke redraws the composer and not the thread (GA-190); the thread
 *  reaches them through `box`. `onCheck`: checks files to add and answers the paths to add (on another computer's
 *  workspace, uploaded there). `onNote`: a sentence for the warning banner (an image that couldn't be pasted, files of a
 *  kept draft that are gone). `onStop` and `pending`: Stop while it answers (none without them). `takesAsked`: the Chief
 *  chat's box, which takes what Ask the Chief typed (HT-14). `autoFocus` (on when absent): the text takes the focus when
 *  the box shows.
 *  HT-85: `draftKey`, the box's draft (lib/drafts.ts): the text, the files and which of them were pasted are saved as you
 *  type and add, and when the box goes; drawn again for the same key, they come back as they were, with nothing pasted,
 *  copied or uploaded again. A draft kept from before a restart has its files checked again first: one that is gone is
 *  dropped, and the banner says which. A `remote:` path (another computer's workspace) is kept as it is. */
export function Composer({ box, draftKey, words, onCheck, onNote, onSend, onStop, onResume, working, disabled, busy, pending, editor, picker, coordinators,
  takesAsked = false, autoFocus = true, picks: withPicks = false, runsOn }: {
  box: React.Ref<ComposerText>; draftKey: string; words: ComposerWords; onCheck: (paths: string[]) => Promise<string[]>;
  onNote: (note: string) => void;
  onSend: (text?: string) => void; onStop?: () => void;
  /** After Stop (ChatMessage's endsStopped): Send in the empty box says Resume and calls this, as T3 Code's Resume thread. */
  onResume?: () => void;
  working: boolean; disabled: boolean; busy: boolean; pending?: ChatButtons;
  editor: React.MutableRefObject<EditorHandle | null>; picker?: ReactNode; coordinators?: ReactNode; takesAsked?: boolean; autoFocus?: boolean;
  /** HT-23: a pill per project named with @, whose pick goes with the message (`box.picks`). */
  picks?: boolean;
  /** HT-123: the one trigger in the pills' place (the Chief chat's), given the projects named with @ (with `picks`) and
   *  their picks for this message; the pills (`picker`, `coordinators`, the projects') don't show then. */
  runsOn?: (projects: RequestProjects) => ReactNode;
}) {
  // HT-14: Ask the Chief for a card (lib/askChief.ts) opens the chat with `@<project> ` typed, the cursor after it
  const [asked] = useState(() => (takesAsked ? peekTyped() : null));
  // HT-85: what the box held when it was last drawn for this key, and whether that was before a restart
  const [kept] = useState(() => readDraft(draftKey));
  const [fromBefore] = useState(() => kept !== null && !savedThisRun(draftKey));
  const [start] = useState(() => startText(asked, kept?.text ?? ""));
  const [value, setValue] = useState(start.text);
  // Files added to the message (+ → Add files, dropped on the page, or an image pasted): their paths, until it is sent.
  const [files, setFiles] = useState<string[]>(() => kept?.files ?? []);
  // Images pasted from the clipboard (GA-304): their chips say so, instead of naming the folder Hersir saved them in.
  const [pasted, setPasted] = useState<string[]>(() => kept?.pasted ?? []);
  useEffect(() => { if (asked !== null) clearTyped(); }, [asked]);
  const valueRef = useRef(value);
  valueRef.current = value;
  const filesRef = useRef(files);
  filesRef.current = files;
  // HT-23: the pills' picks, by project key, until the message is sent (the box emptied): the next message has none
  const [picked, setPicked] = useState<Picks>({});
  const pickedRef = useRef(picked);
  pickedRef.current = picked;
  const named = useMemo(() => (withPicks ? namedProjects(value) : []), [withPicks, value]);
  const pickFor = useCallback((key: string, line: RunsOn | null) => setPicked((p) => {
    const next = { ...p };
    if (line) next[key] = line;
    else delete next[key];
    return next;
  }), []);
  // HT-85: the draft as the box holds it now, saved for `draftKey`
  const now = useRef({ key: draftKey, value, files, pasted });
  now.current = { key: draftKey, value, files, pasted };
  const save = useCallback(() => { const d = now.current; saveDraft(d.key, { text: d.value, files: d.files, pasted: d.pasted }); }, []);
  // typing: once it stops for a moment; a file added or removed: at once; the box going (another page): what it holds then
  const typed = useRef(false);
  useEffect(() => {
    if (!typed.current) { typed.current = true; return; }
    const wait = setTimeout(save, DRAFT_WAIT_MS);
    return () => clearTimeout(wait);
  }, [value, save]);
  const added = useRef(false);
  useEffect(() => {
    if (!added.current) { added.current = true; return; }
    save();
  }, [files, pasted, save]);
  useEffect(() => () => save(), [save]);
  // HT-85: after a restart a kept file may be gone (moved, deleted, or a pasted image older than a day, which Hersir removes
  // at start): it is checked again, and one that is gone is dropped with "Not added: …". `remote:` paths stay as they are.
  useEffect(() => {
    const here = fromBefore ? (kept?.files ?? []).filter((p) => !isUpload(p)) : [];
    if (here.length === 0) return;
    let alive = true;
    checkFiles(here).then((r) => {
      const ok = r.ok ?? [];
      const gone = here.filter((p) => !ok.includes(p));
      if (gone.length && alive) setFiles((f) => f.filter((p) => !gone.includes(p)));
      else if (gone.length) {
        // the box went meanwhile: its draft loses them
        const d = readDraft(draftKey);
        if (d) saveDraft(draftKey, { text: d.text, files: d.files.filter((p) => !gone.includes(p)), pasted: d.pasted });
      }
      if (alive && (r.failed ?? []).length) onNote(`Not added: ${r.failed.join("; ")}`);
    }).catch(() => {});
    return () => { alive = false; };
  }, []); // eslint-disable-line react-hooks/exhaustive-deps
  // the files `onCheck` lets in are added (a file added twice is listed once)
  const add = async (paths: string[]): Promise<string[]> => {
    const ok = await onCheck(paths);
    if (ok.length) setFiles((f) => addPaths(f, ok));
    return ok;
  };
  useImperativeHandle(box, () => ({
    text: () => valueRef.current, files: () => filesRef.current, set: setValue, add,
    clear: () => clearDraft(draftKey),
    picks: () => picksToSend(valueRef.current, pickedRef.current),
    restore: (text, paths) => { setValue(text); setFiles(paths); },
  }));
  // The draft of this key cleared (a send that worked, also one sent before this box was drawn again): the box empties.
  // It may go before it draws again (a new chat's first message opens that chat): what it saves then is empty.
  useEffect(() => onDraftCleared(draftKey, () => {
    setValue(""); setFiles([]); setPasted([]); setPicked({}); editor.current?.clear();
    now.current = { key: draftKey, value: "", files: [], pasted: [] };
  }), [draftKey, editor]);
  // GA-398: the web app on a phone. Opening a chat there doesn't put the keyboard up.
  const phone = usePhoneLayout();
  useEffect(() => { if (autoFocus && !disabled && !phone) editor.current?.focus(); }, [autoFocus, disabled, editor, phone]);
  // HT-85: Ask the Chief above a draft: the cursor after `@<project> `, not at the draft's end
  useEffect(() => { if (start.at !== null && !disabled && !phone) editor.current?.goto(start.at); }, []); // eslint-disable-line react-hooks/exhaustive-deps
  // on the phone, while picked files go up to the computer; the message waits for them
  const [adding, setAdding] = useState(false);
  const ready = !!value.trim() || files.length > 0;
  const resume = !!onResume && !working && !ready;
  const sendClick = resume ? onResume : () => onSend();
  // A paste with no text, such as a screenshot: Hersir reads the clipboard's image itself (WebKitGTK may not hand it to
  // the page) and saves it as a PNG, which the message adds like a picked file. No image on the clipboard: nothing happens.
  const pasteImage = () => {
    pasteClipboardImage().then(async (path) => {
      if (!path) return;
      setPasted((p) => addPaths(p, [path]));
      // on another computer's workspace the image is uploaded there, and added by its path there (GA-374)
      const there = await add([path]);
      setPasted((p) => addPaths(p, there));
    }).catch((e) => onNote(String(e)));
  };
  // A click in the box around the text (its edges) or on the tips under it puts the cursor in the text, as in one big text field.
  const toText = (e: React.MouseEvent) => {
    if (disabled || (e.target as Element).closest("button, select, label, a, .md-editor, .pop")) return;
    e.preventDefault();
    editor.current?.focus();
  };
  const chips = (
    <PendingFileList paths={files} onRemove={(p) => setFiles((f) => f.filter((x) => x !== p))} disabled={disabled} compact
      under={(p) => (pasted.includes(p) ? "Pasted from the clipboard" : undefined)} />
  );
  // While it answers, Enter sends the message into that answer (HT-63): it reads it at its next step. On a phone's
  // keyboard Enter makes a new line, and the message goes with Send.
  const text = (
    <MarkdownEditor className="composer-editor" toolbar={false} value={value} onChange={setValue} onEnter={phone ? undefined : (md) => onSend(md)} disabled={disabled}
      onPasteNoText={disabled ? undefined : pasteImage}
      pickerUp handle={editor} ariaLabel={words.label} autoFocus={asked !== null && !disabled && !phone}
      placeholder={phone ? words.phone : working ? words.working : words.placeholder} />
  );
  // GA-398, HT-149 (design/pwa-2/README.md, the part Composer): on the phone one rounded box holds the files, the text and
  // under it a row with + on the left (the camera, photos and files, as one sheet: PhoneAttach) and one round button on the
  // right: Send, dim while the box is empty and blue once there is text; while it answers and the box is empty, a square
  // Stop in its place (in text, not teal: teal is for an agent at work). With text while it answers it is Send again: the
  // message goes into that answer (HT-63). Each is 44px to tap, drawn smaller (36 and 32) inside.
  if (phone) {
    const stopping = pending?.busy === "stop";
    return (
      <div className={`composer-box phone-box${disabled ? " disabled" : ""}`} onMouseDown={toText}>
        {chips}
        {text}
        <div className="phone-composer-foot">
          <PhoneAttach disabled={disabled} onAdd={add} onAdding={setAdding} />
          {working && !ready && onStop && pending ? (
            <button className="btn stop-btn" onClick={onStop} disabled={pending.busy !== null} aria-busy={stopping || undefined}
              aria-label={stopping ? "Stopping…" : "Stop"} title={words.stop}>
              <span className="phone-disc">{stopping ? <LoaderCircle className="icon spin" /> : <span className="phone-square" />}</span>
            </button>
          ) : (
            <button type="button" className={`btn phone-send${ready || resume ? " ready" : ""}`} onClick={sendClick} disabled={disabled || busy || adding || !(ready || resume)}
              aria-label={resume ? "Resume" : words.send ?? "Send"} title={resume ? RESUME_TITLE : working ? words.sendWorking : words.send ?? "Send"}>
              <span className="phone-disc"><ArrowUp className="icon" /></span></button>
          )}
        </div>
      </div>
    );
  }
  // HT-53 (like Claude's): the box is taller while empty. Files you add at the top, then the text across the box's width
  // (two lines of room when empty, the placeholder on the first), and at its foot a row with + on the left and Send on the
  // right (Stop beside Send while it answers). The pills (the projects', the Coordinators', the box's own, in that order)
  // sit in that row before Stop and Send, as in Claude and T3 Code. HT-78: the board's box is this one too. HT-123: the
  // Chief chat has one trigger there instead (`runsOn`).
  const pills = !!runsOn || named.length > 0 || !!coordinators || !!picker;
  return (
    <>
      <div className={`composer-box composer-tall${disabled ? " disabled" : ""}`} onMouseDown={toText}>
        {chips}
        {text}
        <div className="composer-input composer-actions">
          <Popover up label="Add to this message" disabled={disabled} button={(open) => (
            <button type="button" className={`btn ghost icon-only composer-plus${open ? " on" : ""}`} disabled={disabled}
              aria-label="Add files or link an item" title="Add files or link an item"><Plus className="icon" /></button>
          )}>
            {(close) => (
              <>
                <button type="button" role="menuitem" className="opt" onClick={() => { close(); pickFiles().then((paths) => { void add(paths); }).catch(() => {}); }}>
                  <Paperclip className="icon sm" />Add files</button>
                <button type="button" role="menuitem" className="opt" onClick={() => { close(); editor.current?.startLink(); }}>
                  <AtSign className="icon sm" />Link an item</button>
              </>
            )}
          </Popover>
          {pills && (
            <div className="composer-pills">
              {runsOn ? runsOn({ keys: named, picks: picked, onPick: pickFor }) : (<>
                {named.length > 0 && <ProjectPills keys={named} picks={picked} onPick={pickFor} />}
                {coordinators}
                {picker}
              </>)}
            </div>
          )}
          {working && onStop && pending && <BusyButton className="btn stop-btn" pending={pending} name="stop" busyLabel="Stopping…" icon={<Square className="icon sm" />} onClick={onStop}
            title={words.stop}>Stop</BusyButton>}
          {(!working || ready) && (
            <button className={`btn primary ${words.send || resume ? "says" : "icon-only"} composer-send`} onClick={sendClick} disabled={disabled || busy || !(ready || resume)}
              aria-label={resume ? "Resume" : words.send ?? "Send"} title={resume ? RESUME_TITLE : working ? `${words.sendWorking} (Enter)` : `${words.send ?? "Send"} (Enter)`}>
              {resume ? "Resume" : words.send ?? <ArrowUp className="icon" />}</button>
          )}
        </div>
      </div>
    </>
  );
}
