// Files dropped on the window arrive through Tauri's native drag-and-drop event (HTML5 drop never fires in the webview;
// see the spike). One listener hears them all and lib/drop hands each one to a single zone.
// GA-396: the web app (the PWA) has no Tauri: there a zone takes HTML5 drops on its element, and each file goes up to the
// computer through the web app's client first (lib/webApp's uploader), so the zone gets `remote:` paths as on another
// computer's workspace.
import { useEffect, useRef, useState, type RefObject } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { addDropZone, routeDragDrop } from "./drop";
import { fileUploader, type FileUploader } from "./webApp";

// Started by the first zone and kept: with no zones, an event goes nowhere.
let listening = false;
function listen() {
  if (listening) return;
  listening = true;
  try {
    getCurrentWebview().onDragDropEvent((ev) => routeDragDrop(ev.payload, window.devicePixelRatio)).catch(() => { listening = false; });
  } catch { listening = false; }
}

const hasFiles = (e: DragEvent) => !!e.dataTransfer && Array.from(e.dataTransfer.types).includes("Files");

/** HTML5 drops on `el` (the web app): files dragged over it light it up; dropped, they go up, then to `drop`. The innermost
 *  zone takes them (a drawer's Files box over the Chat page). */
function html5Zone(el: HTMLElement, upload: FileUploader, hover: (on: boolean) => void, drop: (paths: string[]) => void): () => void {
  let depth = 0;
  const enter = (e: DragEvent) => {
    if (!hasFiles(e)) return;
    e.preventDefault();
    e.stopPropagation();
    depth++;
    hover(true);
  };
  const over = (e: DragEvent) => {
    if (!hasFiles(e)) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.dataTransfer) e.dataTransfer.dropEffect = "copy";
  };
  const leave = (e: DragEvent) => {
    if (!hasFiles(e)) return;
    e.stopPropagation();
    depth = Math.max(0, depth - 1);
    if (depth === 0) hover(false);
  };
  const dropped = (e: DragEvent) => {
    if (!hasFiles(e)) return;
    e.preventDefault();
    e.stopPropagation();
    depth = 0;
    hover(false);
    const files = Array.from(e.dataTransfer?.files ?? []);
    if (files.length) upload(files).then((paths) => { if (paths.length) drop(paths); }, () => {});
  };
  el.addEventListener("dragenter", enter);
  el.addEventListener("dragover", over);
  el.addEventListener("dragleave", leave);
  el.addEventListener("drop", dropped);
  return () => {
    el.removeEventListener("dragenter", enter);
    el.removeEventListener("dragover", over);
    el.removeEventListener("dragleave", leave);
    el.removeEventListener("drop", dropped);
  };
}

/** Makes the element a drop zone while `on`, and says whether dragged files are over it. `modal`: see DropZone. */
export function useDropZone(ref: RefObject<HTMLElement | null>, onDrop: (paths: string[]) => void, { on = true, modal = false } = {}): boolean {
  const [hover, setHover] = useState(false);
  const dropRef = useRef(onDrop);
  dropRef.current = onDrop;
  useEffect(() => {
    if (!on) return;
    const upload = fileUploader();
    if (upload && !isTauri()) {
      const el = ref.current;
      if (!el) return;
      const remove = html5Zone(el, upload, setHover, (paths) => dropRef.current(paths));
      return () => { remove(); setHover(false); };
    }
    listen();
    const remove = addDropZone({ rect: () => ref.current?.getBoundingClientRect() ?? null, modal, hover: setHover, drop: (paths) => dropRef.current(paths) });
    return () => { remove(); setHover(false); };
  }, [ref, on, modal]);
  return hover;
}
