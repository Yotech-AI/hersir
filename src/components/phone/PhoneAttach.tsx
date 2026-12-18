// Under the phone's message box (GA-398; design/hersir-phone.md P10): Take a photo (the camera), Add photos (the
// library) and Add files, each a 44px button over a file input. On a phone `accept="image/*"` offers the camera and the
// library, and `capture` goes straight to the camera. What is picked goes up to the computer first, through the web
// app's client (lib/webApp's uploader, GA-396), and the message then adds the files by their paths there, as a drop does.
import { useRef, useState, type ChangeEvent, type ReactNode, type RefObject } from "react";
import { Camera, ImagePlus, Paperclip } from "lucide-react";
import { fileUploader } from "../../lib/webApp";
import { Icon } from "../../web/Icon";

type Pick = { name: string; label: string; icon: ReactNode; accept?: string; capture?: "environment"; multiple: boolean };

const PICKS: Pick[] = [
  { name: "camera", label: "Take a photo", icon: <Icon icon={Camera} />, accept: "image/*", capture: "environment", multiple: false },
  { name: "photos", label: "Add photos", icon: <Icon icon={ImagePlus} />, accept: "image/*", multiple: true },
  { name: "files", label: "Add files", icon: <Icon icon={Paperclip} />, multiple: true },
];

/** `onAdd`: the picked files' paths on the computer, once they are there. `onAdding`: while files go up (the message
 *  waits for them: Send is off meanwhile). */
export function PhoneAttach({ disabled, onAdd, onAdding }: {
  disabled: boolean; onAdd: (paths: string[]) => unknown; onAdding: (on: boolean) => void;
}) {
  const camera = useRef<HTMLInputElement>(null);
  const photos = useRef<HTMLInputElement>(null);
  const files = useRef<HTMLInputElement>(null);
  const refs: Record<string, RefObject<HTMLInputElement | null>> = { camera, photos, files };
  const [adding, setAdding] = useState(false);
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
  return (
    <div className="phone-attach" aria-busy={adding || undefined}>
      {PICKS.map((p) => (
        <span key={p.name} className="phone-pick">
          <button type="button" className="btn ghost icon-only" aria-label={p.label} title={p.label} disabled={disabled || adding}
            onClick={() => refs[p.name]?.current?.click()}>{p.icon}</button>
          <input ref={refs[p.name]} className="phone-file" type="file" data-pick={p.name} accept={p.accept} capture={p.capture} multiple={p.multiple}
            tabIndex={-1} aria-hidden="true" disabled={disabled || adding} onChange={picked} />
        </span>
      ))}
    </div>
  );
}
