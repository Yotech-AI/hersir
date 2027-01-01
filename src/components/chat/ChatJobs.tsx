// HT-188: the background jobs of a chat (HT-187: commands an answer left running, like one that watches CI), at the end of its
// conversation: a quiet row per job, "Background job: Watch CI · 12 min", with Stop job. The answer itself is done, so nothing
// else in the chat says it goes on. The Chief's chat (ChatThread, also on a phone and on app.hersir.dev) and a Coordinator's
// conversation (CoordinatorChat) each show their own thread's. More than three: the first three, and "and 2 more" opens the rest.
import { useCallback, useEffect, useId, useRef, useState } from "react";
import { chatJobs, onChatChanged, stopChatJob } from "../../api";
import { elapsed } from "../../lib/chatSteps";
import { useWorkspace } from "../../lib/hosts";
import { usePending } from "../../lib/usePending";
import { useClock, whenShown } from "../../lib/windowFocus";
import type { ChatJob } from "../../types";
import { BusyButton } from "../BusyButton";

/** How many rows show before "and 2 more". */
const SHOWN = 3;

/** The background jobs of the thread `threadId`, the oldest first, asked again at each change of a chat. None on a computer
 *  that can't say (an older Hersir, over Remote); an ask that failed later keeps the last list. */
function useChatJobs(threadId: string | null): { jobs: ChatJob[]; reload: () => void } {
  const ws = useWorkspace();
  // whose list it is: another thread's, or another computer's, never shows here
  const of = `${ws.selected ?? ""}\n${threadId ?? ""}`;
  const [found, setFound] = useState<{ of: string; jobs: ChatJob[] } | null>(null);
  const ask = useRef<() => void>(() => {});
  useEffect(() => {
    if (!threadId) return;
    let alive = true, asked = 0, answered = 0;
    let un: (() => void) | undefined;
    const load = () => {
      const n = ++asked;
      chatJobs().then((all) => {
        // an answer that comes after a newer one's says what was
        if (!alive || n < answered) return;
        answered = n;
        setFound({ of, jobs: (all ?? []).filter((j) => j.threadId === threadId) });
      }).catch(() => {});
    };
    ask.current = load;
    load();
    // while the window is hidden, once when it shows again (GA-190)
    const later = whenShown(load);
    onChatChanged(later.run).then((f) => (alive ? (un = f) : f())).catch(() => {});
    return () => { alive = false; un?.(); later.stop(); };
  }, [of, threadId, ws.epoch]);
  const reload = useCallback(() => ask.current(), []);
  return { jobs: found?.of === of ? found.jobs : [], reload };
}

/** One job: what it is, cut with an ellipsis (its title has it whole), how long it runs, and Stop job, which says Stopping…
 *  until the row goes. */
function JobRow({ job, now, onStopped, onError }: { job: ChatJob; now: number; onStopped: () => void; onError: (e: unknown) => void }) {
  const words = useId();
  const pending = usePending<"stop">(() => false);
  return (
    <div className="chat-job">
      <span className="chat-job-words" title={job.what}>
        <span className="chat-job-what" id={words}>{job.what ? `Background job: ${job.what}` : "Background job"}</span>
        <span className="chat-job-time"> · {elapsed(now - job.startedAt)}</span>
      </span>
      <BusyButton type="button" className="btn ghost sm" pending={pending} name="stop" busyLabel="Stopping…" aria-describedby={words}
        onClick={() => pending.act("stop", () => stopChatJob(job.threadId, job.jobId).then(onStopped), onError)}>Stop job</BusyButton>
    </div>
  );
}

/** The rows, with one clock for all of them: it runs only while there is a job. */
function JobRows({ jobs, onStopped, onError }: { jobs: ChatJob[]; onStopped: () => void; onError: (e: unknown) => void }) {
  const now = useClock(1000);
  const [all, setAll] = useState(false);
  const more = jobs.length - SHOWN;
  // once they all fit, a later one folds again
  useEffect(() => { if (more <= 0) setAll(false); }, [more]);
  return (
    <div className="chat-jobs" role="group" aria-label="Background jobs">
      {(all ? jobs : jobs.slice(0, SHOWN)).map((j) => <JobRow key={j.jobId} job={j} now={now} onStopped={onStopped} onError={onError} />)}
      {more > 0 && (
        <button type="button" className="chat-jobs-more" aria-expanded={all} onClick={() => setAll(!all)}>{all ? "Show fewer" : `and ${more} more`}</button>
      )}
    </div>
  );
}

/** The background jobs of the chat `threadId`; nothing while it has none. `onError`: a job couldn't be stopped. */
export function ChatJobs({ threadId, onError }: { threadId: string | null; onError: (e: unknown) => void }) {
  const { jobs, reload } = useChatJobs(threadId);
  return jobs.length > 0 ? <JobRows key={threadId} jobs={jobs} onStopped={reload} onError={onError} /> : null;
}
