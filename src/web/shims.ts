// The Tauri plugins' commands in the web app (research 5.8, *The PWA's client*; GA-396), answered in the browser instead
// of by a computer: the opener opens a web address in a new tab, a file dialog is a file input whose files go up to the
// computer first (their `remote:` paths, as a drop gives them), the clipboard is the browser's, and the window's
// commands do nothing. Anything that needs the computer's own screen says to open it there.
import { ON_A_COMPUTER } from "../lib/webApp";

type Args = Record<string, unknown>;

/** The files picked in a file input, or null when it was closed without any. */
function pick(multiple: boolean, accept: string): Promise<File[] | null> {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.multiple = multiple;
    if (accept) input.accept = accept;
    input.style.display = "none";
    let settled = false;
    const done = (files: File[] | null) => {
      if (settled) return;
      settled = true;
      input.remove();
      resolve(files);
    };
    input.addEventListener("change", () => done(input.files && input.files.length ? Array.from(input.files) : null));
    input.addEventListener("cancel", () => done(null));
    document.body.appendChild(input);
    input.click();
  });
}

/** A dialog's filters as an input's `accept`: `.png,.jpg`. */
function acceptOf(options: Args): string {
  const filters = Array.isArray(options.filters) ? options.filters as { extensions?: unknown }[] : [];
  const exts = filters.flatMap((f) => (Array.isArray(f.extensions) ? f.extensions : [])).filter((e): e is string => typeof e === "string" && e !== "*");
  return exts.map((e) => `.${e.replace(/^\./, "")}`).join(",");
}

/** Answers a plugin's command (`plugin:<name>|<command>`); `upload` sends picked files to the computer. */
export async function plugin(cmd: string, args: Args, upload: (files: File[]) => Promise<string[]>): Promise<unknown> {
  const [name, command] = cmd.slice("plugin:".length).split("|");
  switch (name) {
    case "opener": {
      if (command === "open_url") {
        const url = String(args.url ?? "");
        // only web and mail addresses: a page opens nothing else from the browser
        if (/^(https?:|mailto:)/i.test(url)) window.open(url, "_blank", "noopener,noreferrer");
        return null;
      }
      throw new Error(ON_A_COMPUTER);
    }
    case "dialog": {
      const options = (args.options ?? {}) as Args;
      if (command === "open") {
        if (options.directory) throw new Error(ON_A_COMPUTER);
        const files = await pick(!!options.multiple, acceptOf(options));
        if (!files) return null;
        const paths = await upload(files);
        if (paths.length === 0) return null;
        return options.multiple ? paths : paths[0];
      }
      if (command === "message") {
        window.alert(String(args.message ?? ""));
        return "Ok";
      }
      if (command === "ask" || command === "confirm") return window.confirm(String(args.message ?? ""));
      throw new Error(ON_A_COMPUTER);
    }
    case "clipboard-manager": {
      if (command === "read_text") return navigator.clipboard.readText();
      if (command === "write_text") { await navigator.clipboard.writeText(String(args.text ?? "")); return null; }
      if (command === "clear") { await navigator.clipboard.writeText(""); return null; }
      throw new Error("The browser can't do this with the clipboard.");
    }
    // the window, the webview, the app's menu and tray: the browser's tab has none of them
    default:
      return null;
  }
}
