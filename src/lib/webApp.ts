// The PWA (GA-396): the same screens as the app, in a browser at app.hersir.dev, showing only the Chief's chat. src/web/
// marks it at its start; the app and its tests never do, so they are unchanged.
let web = false;

/** Whether this is the web app (the PWA), not the desktop app. */
export const isWebApp = (): boolean => web;

/** src/web/main.ts, before anything is drawn. */
export function markWebApp(): void {
  web = true;
}

let device: { id: string } | null = null;

/** HT-179: this browser as a device of your account (its Hersir Cloud id), so the chat knows which messages were sent from
 *  here. It is no computer and has no projects, so it isn't one of lib/hosts' hosts. Null in the desktop app. */
export const webDevice = (): { id: string } | null => device;

/** src/web/main.ts, once signed in and before the chat is drawn. */
export function setWebDevice(id: string): void {
  device = { id };
}

/** What the web app shows for every place but the Chief's chat, word for word. */
export const ON_A_COMPUTER = "Open this on a computer.";

/** Sends files to the computer the web app works with: their `remote:` paths there, which check_files and send_chat take.
 *  A file that can't go is left out; the web app says why. */
export type FileUploader = (files: File[]) => Promise<string[]>;
let uploader: FileUploader | null = null;

/** The web app's client registers how files go up (src/web/main.ts); the desktop app has none. */
export function setFileUploader(f: FileUploader | null): void {
  uploader = f;
}

/** The web app's uploader, or null in the desktop app (and in tests). */
export const fileUploader = (): FileUploader | null => uploader;
