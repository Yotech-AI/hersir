// The phone's + in the text box (GA-398; HT-149, design/pwa-2/README.md, the part Composer): one + under the text on the
// left, which opens a sheet with Take a photo (the camera), Add photos (the library) and Add files. Each row opens its own
// file input; on a phone `accept="image/*"` offers the camera and the library, and `capture` goes straight to the camera.
// The inputs stay on the page while the sheet closes, so what is picked still comes in. What is picked goes up to the
// computer first, through the web app's client (lib/webApp's uploader, GA-396), and the message then adds the files by
// their paths there, as a drop does.
import { useRef, useState, type ChangeEvent, type RefObject } from "react";
import { Camera, ImagePlus, LoaderCircle, Paperclip, Plus, type LucideIcon } from "lucide-react";
import { Icon } from "../../web/Icon";
import { fileUploader } from "../../lib/webApp";
import { BottomSheet } from "./BottomSheet";

type Pick = { name: "camera" | "photos" | "files"; label: string; icon: LucideIcon; accept?: string; capture?: "environment"; multiple: boolean };

const PICKS: Pick[] = [
  { name: "camera", label: "Take a photo", icon: Camera, accept: "image/*", capture: "environment", multiple: false },
  { name: "photos", label: "Add photos", icon: ImagePlus, accept: "image/*", multiple: true },
  { name: "files", label: "Add files", icon: Paperclip, multiple: true },
];

/** The + button's name, and the sheet's title. */
export const ATTACH_LABEL = "Add photos or files";
export const ATTACH_TITLE = "Add to this message";

/** `onAdd`: the picked files' paths on the computer, once they are there. `onAdding`: while files go up (the message
 *  waits for them: Send is off meanwhile, and + spins). */
export function PhoneAttach({ disabled, onAdd, onAdding }: {
  disabled: boolean; onAdd: (paths: string[]) => unknown; onAdding: (on: boolean) => void;
}) {
  const camera = useRef<HTMLInputElement>(null);
  const photos = useRef<HTMLInputElement>(null);
  const files = useRef<HTMLInputElement>(null);
  const refs: Record<Pick["name"], RefObject<HTMLInputElement | null>> = { camera, photos, files };
  const [adding, setAdding] = useState(false);
  const [open, setOpen] = useState(false);
  const picked = (e: ChangeEvent<HTMLInputElement>) => {
    const input = e.currentTarget;
    const list = Array.from(input.files ?? []);
    // the same photo can be picked again after it was removed
    input.value = "";
    const upload = fileUploader();
    if (list.length === 0 || !upload) return;
    setAdding(true);
    onAdding(true);
    // a file that can't go up is left out, and the web app's banner says why (src/web/main.ts)
    upload(list).then((paths) => { if (paths.length) return onAdd(paths); }).catch(() => {})
      .finally(() => { setAdding(false); onAdding(false); });
  };
  // the row opens its input while the tap is still a tap (a browser opens a file picker only then), and the sheet closes
  const pick = (p: Pick) => { refs[p.name].current?.click(); setOpen(false); };
  const off = disabled || adding;
  return (
    // a press in the sheet isn't a press in the text box around it (Composer's toText puts the cursor in the text)
    <span className="phone-attach" aria-busy={adding || undefined} onMouseDown={(e) => e.stopPropagation()}>
      <button type="button" className="phone-plus" aria-label={ATTACH_LABEL} title={ATTACH_LABEL} aria-haspopup="dialog" aria-expanded={open}
        disabled={off} onClick={() => setOpen(true)}>
        {adding ? <Icon icon={LoaderCircle} size={20} className="spin" /> : <Icon icon={Plus} size={20} />}
      </button>
      {PICKS.map((p) => (
        <input key={p.name} ref={refs[p.name]} className="phone-file" type="file" data-pick={p.name} accept={p.accept} capture={p.capture} multiple={p.multiple}
          tabIndex={-1} aria-hidden="true" disabled={off} onChange={picked} />
      ))}
      {open && (
        <BottomSheet title={ATTACH_TITLE} onClose={() => setOpen(false)}>
          <ul className="attach-rows">
            {PICKS.map((p) => (
              <li key={p.name}>
                <button type="button" className="attach-row" onClick={() => pick(p)}>
                  <Icon icon={p.icon} size={20} />{p.label}</button>
              </li>
            ))}
          </ul>
        </BottomSheet>
      )}
    </span>
  );
}
