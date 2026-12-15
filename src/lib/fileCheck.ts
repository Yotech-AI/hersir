// The check of files added to a message, shared by every text box that takes files: the Chief chat's, a Coordinator's
// (components/chat/Composer.tsx) and, HT-78, the board's (components/BoardAsk.tsx). In a module of its own, without the
// Markdown editor, so the board's box can call it before the editor's code has loaded: TasksPage is in the start (GA-190).
import { checkFiles } from "../api";
import { keepUploads } from "./files";
import { useWorkspace } from "./hosts";

/** Checks files to add to a message: a folder or a file over 1 GB is refused with why (`onNote`, "Not added: …"); the
 *  others of the same pick or drop are added: their paths (on another computer's workspace, their paths there once
 *  uploaded, GA-374; only those `remote:` paths, GA-381: a host that answers any other path adds nothing for it). */
export function useFileCheck(onNote: (note: string | null) => void): (paths: string[]) => Promise<string[]> {
  const ws = useWorkspace();
  return async (paths: string[]) => {
    if (paths.length === 0) return [];
    try {
      const answer = await checkFiles(paths);
      const r = ws.remote ? keepUploads(paths.length, answer) : answer;
      onNote(r.failed.length ? `Not added: ${r.failed.join("; ")}` : null);
      return r.ok;
    } catch (e) {
      onNote(String(e));
      return [];
    }
  };
}
