// Files picked or dropped before their task exists: only their paths are kept until Create task adds them. On another
// computer's workspace (GA-381) a file goes up as it is picked, dropped or pasted, and only its `remote:` path is kept.
import type { FileCheck } from "../types";

/** A file's type badge: its extension, at most 4 letters, upper case ("FILE" without one). */
export function fileExt(name: string): string {
  return (name.includes(".") ? name.split(".").pop() ?? "file" : "file").slice(0, 4).toUpperCase();
}

/** A path's last part: the file's name. */
export function fileName(path: string): string {
  return path.split("/").filter(Boolean).pop() ?? path;
}

/** The folder a path is in ("/" for one at the root, "" for a bare name). A file uploaded to another computer (GA-374:
 *  `remote:<upload id>/<name>`) has none to show. */
export function fileFolder(path: string): string {
  if (path.startsWith("remote:")) return "";
  const at = path.replace(/\/+$/, "").lastIndexOf("/");
  return at > 0 ? path.slice(0, at) : at === 0 ? "/" : "";
}

/** `list` and then the paths in `more` it doesn't have yet: a file picked twice is listed once. */
export function addPaths(list: readonly string[], more: readonly string[]): string[] {
  const out = [...list];
  for (const p of more) if (!out.includes(p)) out.push(p);
  return out;
}

/** A file uploaded to another computer, as that computer names it (GA-374, `remote::files::token_parts`):
 *  `remote:<upload id>/<name>`, the id a UUID, the name without folders or what a file system refuses. */
const UPLOAD = /^remote:[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\/[^/\\:*?"<>|\u0000-\u001f\u007f-\u009f]+$/i;
export const isUpload = (path: string) => UPLOAD.test(path);

/** Among a pick's, drop's or paste's failed (after "Not added: "): a path the host answered that isn't an upload. */
export const NOT_UPLOADED = "a file wasn't uploaded, add it again";

/** On another computer's workspace (GA-381): of check_files' answer for `asked` files, only the `remote:` paths, each
 *  once and at most one per file asked about. Anything else the host answered (a path on either computer) is dropped,
 *  and said once among the failed. */
export function keepUploads(asked: number, r: FileCheck): FileCheck {
  const ok = [...new Set((r.ok ?? []).filter(isUpload))].slice(0, asked);
  const failed = r.failed ?? [];
  return { ok, failed: (r.ok ?? []).length > ok.length ? [...failed, NOT_UPLOADED] : failed };
}
