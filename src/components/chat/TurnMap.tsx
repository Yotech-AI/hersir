// T3 Code's turn map: left of the chat, a dash for each turn (a message of yours, lib/chat.ts turnsOf), the turn in view's
// brighter. Resting the pointer on a dash, or tabbing to it, shows your words and the start of the answer beside it; a
// click goes to the turn. None with fewer than two turns.
import { useState } from "react";
import type { Turn } from "../../lib/chat";

export function TurnMap({ turns, current, onGo }: { turns: readonly Turn[]; current: number; onGo: (at: number) => void }) {
  const [shown, setShown] = useState<number | null>(null);
  if (turns.length < 2) return null;
  return (
    <nav className="turn-map" aria-label="Turns" onMouseLeave={() => setShown(null)}>
      {turns.map((t, i) => (
        <button key={t.key} type="button" className={`turn-dash${i === current ? " on" : ""}`} aria-label={`Turn ${i + 1}: ${t.you}`}
          aria-current={i === current ? "location" : undefined}
          onMouseEnter={() => setShown(i)} onFocus={() => setShown(i)} onBlur={() => setShown(null)} onClick={() => onGo(t.at)}>
          {shown === i && <span className="turn-peek" aria-hidden><b>{t.you}</b>{t.answer && <span>{t.answer}</span>}</span>}
        </button>
      ))}
    </nav>
  );
}
