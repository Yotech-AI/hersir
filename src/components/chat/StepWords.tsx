// HT-61: the words of the working line under an answer of the Chief's or a Coordinator's (lib/chatSteps): what it does and for
// how long, counting every second, and once it has had more than one step the whole answer's time, quieter. Before the chat
// knows what the answer does (`live` null: a moment after you send, or always on a Hersir from before HT-61 over Remote),
// "Working" since the line showed.
import { useState } from "react";
import { stepLine, type LiveStep } from "../../lib/chatSteps";
import { useClock } from "../../lib/windowFocus";

export function StepWords({ live }: { live: LiveStep | null }) {
  const now = useClock(1000);
  const [shown] = useState(() => Date.now());
  const { text, total } = stepLine(live ?? { startedAt: shown, step: null, stepSince: shown }, now);
  // one span, so the line's gap stays between the mark and the words
  return <span className="chat-working-words">{text}{total && <span className="chat-working-total"> · {total}</span>}</span>;
}
