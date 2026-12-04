/// <reference types="vite/client" />

/** The app's version (package.json), defined by vite.config.ts in the web mode (GA-396). */
declare const __APP_VERSION__: string;
/** A test fixture's device for the web app (GA-396): HERSIR_WEB_FIXTURE's file, null in `npm run build:web`. */
declare const __HERSIR_WEB_FIXTURE__: import("./web/device").DeviceFixture | null;
