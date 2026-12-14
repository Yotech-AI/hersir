// HT-60: whether a conversation follows its end, and telling your own scroll from Hersir's.
// - A scroll you make (the wheel or the touchpad, a finger, PageUp, Home, the arrow keys, dragging the scroll bar) is
//   known by its input on the scroller. Up stops following at once, also while the answer streams; while that input is
//   fresh, Hersir doesn't put the view at the end, so a smooth scroll isn't undone by the next words. While your input
//   went up, a scroll down isn't yours but the page's (a list's correction): it doesn't make the chat follow again.
// - Back within 80 px of the end, by your own scroll, it follows again; and when you send, or with Jump to the latest.
// - `away`: it doesn't follow and there is more below, which is when Jump to the latest shows.
import { useCallback, useEffect, useRef, useState, type RefObject } from "react";

/** How near the end (in px) counts as at the end: there, the chat follows. */
export const FOLLOW_NEAR = 80;
/** How long (ms) after your last wheel, touch or key a scroll still counts as yours. */
const YOURS_FOR = 500;
const UP_KEYS = new Set(["PageUp", "Home", "ArrowUp"]);
const SCROLL_KEYS = new Set([...UP_KEYS, "PageDown", "End", "ArrowDown", " "]);

const editable = (t: EventTarget | null) =>
  t instanceof Element && !!t.closest("input, textarea, select, [contenteditable]:not([contenteditable='false']), .md-editor, .cm-editor");

/** `onUp`: you scroll up, before the scroll event comes (ChatThread drops its list's waiting correction there). */
export function useFollow(scroller: RefObject<HTMLElement | null>, onUp?: () => void) {
  const pinned = useRef(true);
  const upHook = useRef(onUp);
  upHook.current = onUp;
  /** Which way your last input went: null for the scroll bar, which goes both ways. */
  const went = useRef<"up" | "down" | null>(null);
  const [away, setAway] = useState(false);
  const yoursUntil = useRef(0);
  const dragging = useRef(false);
  const touchY = useRef<number | null>(null);
  const lastTop = useRef(0);

  /** Jump to the latest shows when it doesn't follow and there is more below. */
  const sync = useCallback(() => {
    const s = scroller.current;
    setAway(!!s && !pinned.current && s.scrollHeight - s.scrollTop - s.clientHeight > 1);
  }, [scroller]);
  /** Your scroll input on the scroller is fresh: scroll events now are yours. */
  const yours = useCallback(() => dragging.current || Date.now() < yoursUntil.current, []);
  const mark = (dir: "up" | "down" | null = "down") => { yoursUntil.current = Date.now() + YOURS_FOR; went.current = dir; };
  /** You go up: following stops now, before the scroll event comes. */
  const up = () => {
    const s = scroller.current;
    mark("up");
    upHook.current?.();
    if (!s || s.scrollTop <= 0) return;
    pinned.current = false;
    sync();
  };
  /** Follow again (you sent, or Jump to the latest): the next render or resize puts the view at the end. */
  const pin = useCallback(() => {
    pinned.current = true;
    yoursUntil.current = 0;
    setAway(false);
  }, []);
  /** Stop following without a scroll of yours (the chat opens at a message, a block of Waiting for you is shown). */
  const unpin = useCallback(() => { pinned.current = false; }, []);
  /** At the end, while it follows and you aren't scrolling: what the follow effects and resize watchers call. */
  const follow = useCallback(() => {
    const s = scroller.current;
    if (s && pinned.current && !yours()) s.scrollTop = s.scrollHeight;
  }, [scroller, yours]);
  /** Jump to the latest: to the end, and it follows again. */
  const jump = useCallback(() => {
    const s = scroller.current;
    pin();
    dragging.current = false;
    if (s) s.scrollTop = s.scrollHeight;
  }, [scroller, pin]);
  /** For the scroller's onScroll, when the scroll is yours: up stops following, back near the end follows again.
   *  Returns false when the scroll isn't yours, for the caller to decide. */
  const onYourScroll = useCallback((s: HTMLElement): boolean => {
    const wentUp = s.scrollTop < lastTop.current, wentDown = s.scrollTop > lastTop.current;
    lastTop.current = s.scrollTop;
    if (!yours()) return false;
    // you went up and the view went down: the page's, not yours; the chat still doesn't follow
    if (went.current === "up" && wentDown) { pinned.current = false; return true; }
    pinned.current = !wentUp && s.scrollHeight - s.scrollTop - s.clientHeight < FOLLOW_NEAR;
    return true;
  }, [yours]);

  // The wheel, a finger, the scroll bar on the scroller; keys anywhere but in a text box (with the focus on the page, the
  // keys scroll what was clicked last).
  useEffect(() => {
    const s = scroller.current;
    if (!s) return;
    const wheel = (e: WheelEvent) => { if (e.deltaY < 0) up(); else mark(e.deltaY > 0 ? "down" : went.current); };
    const touchStart = (e: TouchEvent) => { touchY.current = e.touches[0]?.clientY ?? null; mark(null); };
    const touchMove = (e: TouchEvent) => {
      const y = e.touches[0]?.clientY, was = touchY.current;
      touchY.current = y ?? null;
      if (y !== undefined && was !== null && y > was) up(); else mark(y !== undefined && was !== null && y < was ? "down" : went.current);
    };
    const touchEnd = () => { touchY.current = null; yoursUntil.current = Date.now() + YOURS_FOR; };
    // the scroll bar is the scroller's own: a press on it has the scroller as its target
    const press = (e: PointerEvent) => { if (e.target === s) { dragging.current = true; went.current = null; } };
    const release = () => { if (dragging.current) { dragging.current = false; mark(null); } };
    const key = (e: KeyboardEvent) => {
      if (!SCROLL_KEYS.has(e.key) || e.altKey || e.ctrlKey || e.metaKey || editable(e.target)) return;
      const t = e.target;
      const inside = t instanceof Node && s.contains(t);
      if (!inside && t !== document.body && t !== document.documentElement) return;
      const goesUp = UP_KEYS.has(e.key) || (e.key === " " && e.shiftKey);
      // a key on the page itself may scroll another conversation: here it only waits for the scroll to say
      if (goesUp && inside) up(); else mark(goesUp ? "up" : "down");
    };
    s.addEventListener("wheel", wheel, { passive: true });
    s.addEventListener("touchstart", touchStart, { passive: true });
    s.addEventListener("touchmove", touchMove, { passive: true });
    s.addEventListener("touchend", touchEnd, { passive: true });
    s.addEventListener("pointerdown", press);
    window.addEventListener("pointerup", release);
    window.addEventListener("pointercancel", release);
    document.addEventListener("keydown", key, true);
    return () => {
      s.removeEventListener("wheel", wheel);
      s.removeEventListener("touchstart", touchStart);
      s.removeEventListener("touchmove", touchMove);
      s.removeEventListener("touchend", touchEnd);
      s.removeEventListener("pointerdown", press);
      window.removeEventListener("pointerup", release);
      window.removeEventListener("pointercancel", release);
      document.removeEventListener("keydown", key, true);
    };
  }, [scroller]); // eslint-disable-line react-hooks/exhaustive-deps

  return { pinned, away, sync, pin, unpin, follow, jump, onYourScroll, yours };
}
