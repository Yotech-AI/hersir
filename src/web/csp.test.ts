// GA-396 QA: the web app's strict Content-Security-Policy (research 3.13 point 4) and its Reverb address: in
// `npm run build:web` scripts come only from the origin (no inline script, no eval) and it connects only to
// https://cloud.hersir.dev, wss://cloud.hersir.dev and R2; a test fixture's server replaces Hersir Cloud's; only the dev
// server allows its inline module and reload socket. Reverb is wss:// everywhere but on this computer.
// vite.config.ts and web.html are read from disk; node:fs and the config come in through computed specifiers, as in
// chiefTexts.test.ts.
import { describe, expect, it } from "vitest";
import { APP_KEY, socketUrl } from "./reverb";

const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const read = (file: string): string => fs.readFileSync(new URL(file, import.meta.url), "utf8");
const config = await import(/* @vite-ignore */ ["..", "..", "vite.config.ts"].join("/")) as {
  webCsp: (fixture: { server?: string; socket?: string } | null, serve: boolean) => string;
};

/** A policy's directives: name → its sources. */
const directives = (csp: string): Record<string, string[]> =>
  Object.fromEntries(csp.split(";").map((d) => d.trim().split(/\s+/)).filter((d) => d[0]).map(([name, ...src]) => [name, src]));

describe("the web app's Content-Security-Policy (GA-396)", () => {
  it("npm run build:web: scripts only from the origin, no eval and no inline script; it connects only to Hersir Cloud, its Reverb and R2", () => {
    const csp = config.webCsp(null, false);
    const d = directives(csp);
    expect(d["script-src"]).toEqual(["'self'"]);
    expect(d["default-src"]).toEqual(["'self'"]);
    expect(d["connect-src"]).toEqual(["https://cloud.hersir.dev", "wss://cloud.hersir.dev", "https://*.eu.r2.cloudflarestorage.com"]);
    expect(d["object-src"]).toEqual(["'none'"]);
    expect(d["base-uri"]).toEqual(["'none'"]);
    expect(csp).not.toContain("unsafe-eval");
    expect(csp).not.toContain("wasm-unsafe-eval");
    expect(csp).not.toMatch(/\bhttp:\/\//);
    expect(csp).not.toMatch(/\bws:\/\//);
  });

  it("a test fixture's fake Hersir Cloud replaces cloud.hersir.dev in connect-src, its socket too", () => {
    const d = directives(config.webCsp({ server: "http://127.0.0.1:41234" }, false));
    expect(d["connect-src"].slice(0, 2)).toEqual(["http://127.0.0.1:41234", "ws://127.0.0.1:41234"]);
    expect(d["script-src"]).toEqual(["'self'"]);
    const own = directives(config.webCsp({ server: "https://cloud.example", socket: "https://reverb.example:8443" }, false));
    expect(own["connect-src"].slice(0, 2)).toEqual(["https://cloud.example", "wss://reverb.example:8443"]);
  });

  it("only the dev server (npm run web) allows its inline module and its reload socket", () => {
    const d = directives(config.webCsp(null, true));
    expect(d["script-src"]).toEqual(["'self'", "'unsafe-inline'"]);
    expect(d["connect-src"]).toContain("ws://127.0.0.1:*");
    expect(config.webCsp(null, true)).not.toContain("unsafe-eval");
  });

  it("web.html carries the policy as its first meta after the charset, starts src/web/main.ts as a module, and sends no referrer", () => {
    const html = read("../../web.html");
    expect(html).toContain('<meta http-equiv="Content-Security-Policy" content="%HERSIR_CSP%" />');
    expect(html.indexOf("Content-Security-Policy")).toBeLessThan(html.indexOf("<script"));
    expect(html).toContain('<script type="module" src="/src/web/main.ts"></script>');
    expect(html).toContain('<meta name="referrer" content="no-referrer" />');
    // no inline script the policy would have to allow
    expect(html.match(/<script\b[^>]*>/g)).toEqual(['<script type="module" src="/src/web/main.ts">']);
  });

  it("npm run build:web is its own vite mode, beside docs-web and mcp-app; npm run build doesn't build it", () => {
    const pkg = JSON.parse(read("../../package.json")) as { scripts: Record<string, string> };
    expect(pkg.scripts["build:web"]).toBe("vite build --mode web");
    expect(pkg.scripts.build).not.toContain("--mode web");
    expect(read("../../vite.config.ts")).toContain('rolldownOptions: { input: "web.html" }');
  });
});

describe("Reverb's address in the browser (GA-396)", () => {
  it("wss://cloud.hersir.dev/app/<pusher.rs's key>, with the Pusher protocol 7", () => {
    const url = new URL(socketUrl("https://cloud.hersir.dev", APP_KEY, "0.22.1"));
    expect(url.protocol).toBe("wss:");
    expect(url.host).toBe("cloud.hersir.dev");
    expect(url.pathname).toBe(`/app/${APP_KEY}`);
    expect(url.searchParams.get("protocol")).toBe("7");
    const pusher = read("../../crates/gizai-cloud-client/src/pusher.rs");
    expect(pusher).toContain(`"${APP_KEY}"`);
  });

  it("ws:// only for a server on this computer; anywhere else an http server is refused", () => {
    expect(socketUrl("http://127.0.0.1:41234", APP_KEY, "0.22.1")).toMatch(/^ws:\/\/127\.0\.0\.1:41234\/app\//);
    expect(socketUrl("http://localhost:8080", APP_KEY, "0.22.1")).toMatch(/^ws:\/\/localhost:8080\//);
    expect(() => socketUrl("http://cloud.hersir.dev", APP_KEY, "0.22.1")).toThrow("isn't secure");
    expect(() => socketUrl("ftp://cloud.hersir.dev", APP_KEY, "0.22.1")).toThrow();
  });
});
