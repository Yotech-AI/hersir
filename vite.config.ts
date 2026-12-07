import { existsSync, readFile, readFileSync, renameSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";
import { viteSingleFile } from "vite-plugin-singlefile";

const watch = { ignored: ["**/src-tauri/**", "**/crates/**", "**/target/**"] };

/** GA-185: in the browser mode the address without a page is browser.html, GizAi's screens with the fake backend. */
const browserPage = (): Plugin => ({
  name: "gizai-browser-page",
  configureServer(server) {
    server.middlewares.use((req, _res, next) => {
      if (req.url === "/" || req.url?.startsWith("/?")) req.url = `/browser.html${req.url.slice(1)}`;
      next();
    });
  },
});

/** GA-343: the board view for Claude Desktop, as `npm run build` makes it (`vite build --mode mcp-app`). */
const MCP_APP = fileURLToPath(new URL("src-tauri/mcp-app/mcp-app.html", import.meta.url));

/** GA-343: in the mcp-host mode the address without a page is mcp-host.html, the stand-in host, and /built/mcp-app.html
 *  is the board view's one file as built, read again at each request. */
const mcpHostPage = (): Plugin => ({
  name: "hersir-mcp-host-page",
  configureServer(server) {
    server.middlewares.use((req, res, next) => {
      if (req.url === "/" || req.url?.startsWith("/?")) req.url = `/mcp-host.html${req.url.slice(1)}`;
      if (req.url?.split("?")[0] !== "/built/mcp-app.html") return next();
      readFile(MCP_APP, (err, html) => {
        res.setHeader("Cache-Control", "no-store");
        if (err) {
          res.statusCode = 404;
          res.setHeader("Content-Type", "text/plain; charset=utf-8");
          res.end("The board view isn't built yet: run npm run build:mcp-app (or npm run build).");
          return;
        }
        res.setHeader("Content-Type", "text/html; charset=utf-8");
        res.end(html);
      });
    });
  },
});

/** GA-396: the PWA's Hersir Cloud. `npm run build:web` talks only to cloud.hersir.dev and R2; a test build or dev server
 *  started with HERSIR_WEB_FIXTURE=<file.json> (a device's keys and token, src/web/device.ts) talks to the fixture's server
 *  (and socket) instead, such as the fake Hersir Cloud on 127.0.0.1. HERSIR_WEB_R2 replaces R2's address. */
const HERSIR_CLOUD = "https://cloud.hersir.dev";
const R2 = "https://*.eu.r2.cloudflarestorage.com";
type WebFixture = { server?: string; socket?: string } & Record<string, unknown>;
const webFixture = (): WebFixture | null => {
  const file = process.env.HERSIR_WEB_FIXTURE;
  return file ? JSON.parse(readFileSync(file, "utf8")) as WebFixture : null;
};
/** The origin of a server, and its socket's (wss:// for https, ws:// for http). */
const origins = (server: string, socket?: string): string[] => {
  const u = new URL(server);
  const s = socket ? new URL(socket) : null;
  const ws = s ? `${s.protocol.replace("http", "ws")}//${s.host}` : `${u.protocol === "https:" ? "wss:" : "ws:"}//${u.host}`;
  return [u.origin, ws];
};
/** The PWA's Content-Security-Policy (research 3.13): scripts only from its own origin and no eval; it connects only to
 *  Hersir Cloud, its Reverb and R2. The dev server (`npm run web`) also allows its own inline module (React's refresh)
 *  and its reload socket; a build never does. */
export function webCsp(fixture: WebFixture | null, serve: boolean): string {
  const connect = [...origins(fixture?.server || HERSIR_CLOUD, fixture?.socket), process.env.HERSIR_WEB_R2 || R2];
  if (serve) connect.push("'self'", "ws://127.0.0.1:*", "ws://localhost:*");
  return [
    "default-src 'self'",
    `script-src 'self'${serve ? " 'unsafe-inline'" : ""}`,
    "style-src 'self' 'unsafe-inline'",
    "img-src 'self' data: blob:",
    "font-src 'self' data:",
    "media-src 'self' blob:",
    `connect-src ${connect.join(" ")}`,
    "worker-src 'self'",
    "manifest-src 'self'",
    "object-src 'none'",
    "base-uri 'none'",
    "form-action 'none'",
  ].join("; ");
}

/** GA-397: the Hersir Cloud a test build signs in to and pairs through: HERSIR_WEB_CLOUD (and HERSIR_WEB_SOCKET for a
 *  Reverb on its own port), else a fixture's server; null in `npm run build:web` (cloud.hersir.dev). */
const webCloud = (fixture: WebFixture | null): { server: string; socket?: string } | null => {
  const server = (process.env.HERSIR_WEB_CLOUD || fixture?.server || "").trim().replace(/\/+$/, "");
  if (!server) return null;
  const socket = (process.env.HERSIR_WEB_CLOUD ? process.env.HERSIR_WEB_SOCKET : fixture?.socket)?.trim();
  return { server, ...(socket ? { socket } : {}) };
};

/** GA-397: the PWA's own addresses besides `/`: Hersir Cloud sends the tab back to /callback, and a computer's QR link
 *  opens /pair. Each is the PWA's page (Cloudflare serves it for them too, as a single-page app). */
const webPath = (url: string | undefined): boolean => !!url && /^\/(callback|pair)\/?(\?|#|$)/.test(url);

/** GA-396: web.html with its Content-Security-Policy; the address without a page is web.html in the dev server, and the
 *  build names it index.html, as Cloudflare serves a folder's page. */
const webPage = (fixture: WebFixture | null): Plugin => {
  let serve = false;
  let outDir = "";
  return {
    name: "hersir-web-page",
    configResolved(c) { serve = c.command === "serve"; outDir = c.build.outDir; },
    configureServer(server) {
      server.middlewares.use((req, _res, next) => {
        if (req.url === "/" || req.url?.startsWith("/?")) req.url = `/web.html${req.url.slice(1)}`;
        else if (webPath(req.url)) req.url = `/web.html${req.url!.replace(/^\/[a-z]+\/?/, "")}`;
        next();
      });
    },
    configurePreviewServer(server) {
      server.middlewares.use((req, _res, next) => {
        if (webPath(req.url)) req.url = `/index.html${req.url!.replace(/^\/[a-z]+\/?/, "")}`;
        next();
      });
    },
    transformIndexHtml(html) {
      return html.replace("%HERSIR_CSP%", webCsp(webCloud(fixture), serve));
    },
    closeBundle() {
      const page = `${outDir}/web.html`;
      if (!serve && existsSync(page)) renameSync(page, `${outDir}/index.html`);
    },
  };
};

/** A dev server for a run's preview: 127.0.0.1 at the port in HERSIR_PREVIEW_PORT (GIZAI_PREVIEW_PORT before 0.17.0). */
const preview = (port: number) => ({ host: "127.0.0.1", port: Number(process.env.HERSIR_PREVIEW_PORT || process.env.GIZAI_PREVIEW_PORT) || port,
  strictPort: true, watch });

// Tauri expects a fixed dev port; production builds are served by Tauri's custom protocol.
// `vite --mode browser` (npm run browser, GA-185): GizAi's screens in a plain browser with a fake backend (browser.html,
// src/browser/), on 127.0.0.1 at the port a run's preview gets in HERSIR_PREVIEW_PORT (or GIZAI_PREVIEW_PORT, the name before
// 0.17.0; 1430 without either). The build below
// has only index.html, so the app never contains it.
// GA-343: `vite build --mode mcp-app` (in npm run build) makes the board view for Claude Desktop, mcp-app.html and
// src/widget, into one HTML file in src-tauri/mcp-app, which Hersir embeds (src-tauri/build.rs). `vite --mode mcp-host`
// (npm run mcp-host) serves the stand-in host page for development and QA (mcp-host.html, src/widget-host/), at the
// preview port (1431 without one); neither build has it.
// `vite build --mode docs-web` (in npm run build) makes a project's Docs page for a browser, docs.html and src/docs, into one
// HTML file in src-tauri/docs-web, which Hersir embeds (src-tauri/build.rs) and its docs server serves.
// GA-396: `vite build --mode web` (npm run build:web) makes the PWA, web.html and src/web, as static files in dist-web
// (index.html and its assets), for app.hersir.dev; `vite --mode web` (npm run web) serves it for development at the
// preview port (1432 without one), and `vite preview --mode web` serves the build. Neither the app's build nor its other
// modes have it.
export default defineConfig(({ mode }) => {
  if (mode === "web") {
    const fixture = webFixture();
    return {
      plugins: [react(), webPage(fixture)],
      cacheDir: "node_modules/.vite-web",
      clearScreen: false,
      define: {
        __APP_VERSION__: JSON.stringify(process.env.npm_package_version || JSON.parse(readFileSync(new URL("package.json", import.meta.url), "utf8")).version),
        // a test fixture's device, never in npm run build:web (src/web/device.ts)
        __HERSIR_WEB_FIXTURE__: JSON.stringify(fixture),
        // GA-397: a test build's Hersir Cloud (HERSIR_WEB_CLOUD), null for cloud.hersir.dev
        __HERSIR_WEB_CLOUD__: JSON.stringify(webCloud(fixture)),
      },
      server: preview(1432),
      preview: { host: "127.0.0.1", port: Number(process.env.HERSIR_PREVIEW_PORT) || 1433, strictPort: true },
      build: {
        // X25519 in WebCrypto: Safari 17, Chrome 133, Firefox 130
        target: "es2022", outDir: "dist-web", emptyOutDir: true, chunkSizeWarningLimit: 2000,
        rolldownOptions: { input: "web.html" },
      },
    };
  }
  if (mode === "docs-web") {
    return {
      plugins: [react(), viteSingleFile()],
      clearScreen: false,
      // one file, so the docs server's Content-Security-Policy allows its one script by hash; no modulepreload polyfill,
      // which fetches
      build: {
        target: "es2022", outDir: "src-tauri/docs-web", emptyOutDir: false, chunkSizeWarningLimit: 2000, modulePreload: false,
        rolldownOptions: { input: "docs.html" },
      },
    };
  }
  if (mode === "mcp-app") {
    return {
      plugins: [react(), viteSingleFile()],
      clearScreen: false,
      build: {
        // Claude Desktop draws a view in its Chromium; one file, every script, style and font inlined. No modulepreload
        // polyfill: one file has nothing to preload, and the view makes no network call (that polyfill fetches).
        target: "es2022", outDir: "src-tauri/mcp-app", emptyOutDir: false, chunkSizeWarningLimit: 2000, modulePreload: false,
        rolldownOptions: { input: "mcp-app.html" },
      },
    };
  }
  if (mode === "mcp-host") {
    return {
      plugins: [mcpHostPage()],
      cacheDir: "node_modules/.vite-mcp-host",
      clearScreen: false,
      server: preview(1431),
    };
  }
  return {
    plugins: mode === "browser" ? [react(), browserPage()] : [react()],
    // its own prebundled dependencies, apart from the app's dev server (npm run dev), so the two never mix
    ...(mode === "browser" ? { cacheDir: "node_modules/.vite-browser" } : {}),
    clearScreen: false,
    server: mode === "browser" ? preview(1430) : { port: 1420, strictPort: true, watch },
    // Desktop app: local files, so a large chunk costs nothing over the network; what counts is the code a start parses.
    // GA-178: the pages but the board and the self-test load when first needed (App.tsx); GA-190: the drawers too
    // (lib/drawers.tsx), and with them the Markdown editor and CodeMirror. What a start needs stays in one file instead of
    // many small ones.
    build: {
      target: "safari16", outDir: "dist", chunkSizeWarningLimit: 2000,
      rolldownOptions: { output: { codeSplitting: { groups: [
        { name: "index", tags: ["$initial"], priority: 1 },
      ] } } },
    },
  };
});
