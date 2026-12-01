// Files attached to a client, project or task, and files picked for a task that doesn't exist yet. Drops arrive through
// lib/useDropZone (Tauri's native drag-and-drop event), which gives each drop to one zone; "Add files" uses the system file picker.
// On another computer's workspace (GA-381) a file goes up to that computer when it is picked or dropped (`uploadFiles`),
// and only its `remote:` path there is added or kept: this computer's own paths never go to it.
import { useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { Upload, X } from "lucide-react";
import { addFiles, checkFiles, listFiles, openFile, removeFile } from "../api";
import { useData } from "../lib/useData";
import { useDropZone } from "../lib/useDropZone";
import { fileExt as ext, fileFolder, fileName, keepUploads } from "../lib/files";
import { useWorkspace } from "../lib/hosts";
import { formatBytes, relTime } from "../lib/format";
import type { FileCheck, FileOwner } from "../types";

/** The system file picker, several files at once; [] when nothing was picked. */
export async function pickFiles(): Promise<string[]> {
  const sel = await open({ multiple: true, directory: false, title: "Add files" });
  return Array.isArray(sel) ? sel : typeof sel === "string" ? [sel] : [];
}

/** Files picked, dropped or pasted on another computer's workspace, uploaded to it now: check_files uploads them, and
 *  of its answer only the `remote:` paths of these files are kept (GA-381). One that can't be added or uploaded is in
 *  `failed`, with why. */
export async function uploadFiles(paths: string[]): Promise<FileCheck> {
  return keepUploads(paths.length, await checkFiles(paths));
}

/** `readOnly` (an archived card): the files open, but none are added or removed, and drops go elsewhere. */
export function FileDrop({ ownerType, ownerId, emptyText, readOnly }: { ownerType: FileOwner; ownerId: string; emptyText?: string; readOnly?: boolean }) {
  const ref = useRef<HTMLDivElement>(null);
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<string | null>(null);
  const { data: files } = useData(() => listFiles(ownerType, ownerId), [ownerType, ownerId]);
  const ws = useWorkspace();

  const add = async (paths: string[]) => {
    if (paths.length === 0) return;
    setBusy(true); setMsg(null);
    const failed: string[] = [];
    try {
      // on another computer's workspace, uploaded first: only their paths there are added
      let adding = paths;
      if (ws.remote) {
        const up = await uploadFiles(paths);
        failed.push(...up.failed);
        adding = up.ok;
      }
      if (adding.length) failed.push(...(await addFiles(ownerType, ownerId, adding)).failed);
      if (failed.length) setMsg(`Not added: ${failed.join("; ")}`);
    } catch (e) { setMsg(failed.length ? `Not added: ${[...failed, String(e)].join("; ")}` : String(e)); }
    finally { setBusy(false); }
  };
  const hover = useDropZone(ref, add, { on: !readOnly });
  const choose = async () => add(await pickFiles());

  return (
    <div ref={ref} className={`filedrop${hover ? " hover" : ""}${readOnly ? " read-only" : ""}`}>
      {(files ?? []).length > 0 && (
        <ul className="files">
          {(files ?? []).map((f) => (
            <li key={f.id}>
              <button className="file" title={`Open ${f.name}`} onClick={() => openFile(f.id).catch((e) => setMsg(String(e)))}>
                <span className="ext">{ext(f.name)}</span>
                <span className="fname"><b>{f.name}</b><span>{formatBytes(f.sizeBytes)} · {relTime(f.createdAt)}</span></span>
              </button>
              {readOnly ? null : confirm === f.id
                ? <button className="btn sm danger" onClick={() => { setConfirm(null); removeFile(f.id).catch((e) => setMsg(String(e))); }}>Remove?</button>
                : <button className="btn ghost sm icon-only" aria-label={`Remove ${f.name}`} title="Remove" onClick={() => setConfirm(f.id)}><X className="icon" /></button>}
            </li>
          ))}
        </ul>
      )}
      {readOnly ? (files && files.length === 0 && <span className="faint">No attachments.</span>) : (
        <div className="filedrop-bar">
          <span className="faint">{busy ? (ws.remote ? "Uploading…" : "Adding…") : hover ? "Drop to add" : (files ?? []).length ? "Drop more files here, or" : emptyText ?? "Drop files here, or"}</span>
          <button className="btn sm" onClick={choose} disabled={busy}><Upload className="icon" />Add files</button>
        </div>
      )}
      {msg && <div style={{ color: "var(--warning)", fontSize: "var(--fs-sm)" }}>{msg}</div>}
    </div>
  );
}

/** Picked paths, each with its type badge, name, folder and an X that takes it off the list (the New task drawer's Files,
 *  and the chips above the chat's text box with `compact`). Nothing when there are none. `under`: what shows under a
 *  path's name instead of its folder, when it says something (an image pasted into the chat: "Pasted from the clipboard"). */
export function PendingFileList({ paths, onRemove, disabled, compact, under }: {
  paths: string[]; onRemove: (path: string) => void; disabled?: boolean; compact?: boolean; under?: (path: string) => string | undefined;
}) {
  if (paths.length === 0) return null;
  return (
    <ul className={`files${compact ? " compact" : ""}`} aria-label="Files to add">
      {paths.map((p) => {
        const name = fileName(p);
        return (
          <li key={p}>
            <span className="file pending" title={p}>
              <span className="ext">{ext(name)}</span>
              <span className="fname"><b>{name}</b><span>{under?.(p) ?? fileFolder(p)}</span></span>
            </span>
            <button type="button" className="btn ghost sm icon-only" aria-label={`Remove ${name}`} title="Remove" disabled={disabled} onClick={() => onRemove(p)}>
              <X className="icon" /></button>
          </li>
        );
      })}
    </ul>
  );
}

/** Files picked for a task that doesn't exist yet (the New task drawer): only their paths, nothing is copied until the task
 *  is created. It sits in a drawer, so every drop goes here while it is open. `disabled` (the task is being created, or
 *  exists): drops still come here, so none reach the page behind, but they change nothing. `adding`: the files are being added.
 *  `uploading`: files picked on another computer's workspace are going up to it (GA-381). `note`: what wasn't added, and why. */
export function PendingFiles({ paths, onAdd, onRemove, adding, uploading, disabled, note }: {
  paths: string[]; onAdd: (paths: string[]) => void; onRemove: (path: string) => void; adding?: boolean; uploading?: boolean; disabled?: boolean;
  note?: string | null;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const over = useDropZone(ref, (dropped) => { if (!disabled) onAdd(dropped); }, { modal: true });
  const hover = over && !disabled;
  // Files dropped anywhere land here: bring the list into view, so the drop shows.
  useEffect(() => { if (hover) ref.current?.scrollIntoView({ block: "nearest" }); }, [hover]);
  const choose = async () => {
    const picked = await pickFiles();
    if (picked.length) onAdd(picked);
  };

  return (
    <div ref={ref} className={`filedrop${hover ? " hover" : ""}`}>
      <PendingFileList paths={paths} onRemove={onRemove} disabled={disabled} />
      <div className="filedrop-bar">
        <span className="faint">{adding ? "Adding…" : uploading ? "Uploading…" : hover ? "Drop to add" : paths.length ? "Drop more files here, or" : "Drop files here, or"}</span>
        <button type="button" className="btn sm" onClick={choose} disabled={disabled}><Upload className="icon" />Add files</button>
      </div>
      {note && <div style={{ color: "var(--warning)", fontSize: "var(--fs-sm)" }}>{note}</div>}
    </div>
  );
}
