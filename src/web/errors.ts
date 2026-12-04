// Hersir Cloud's refusals as the PWA reads them (GA-397): a 401 means this device's token no longer works (signed out, or
// removed on the account page), and the PWA goes back to signing in.

/** Hersir Cloud refused a call: its status and its error's code (`signed_out`, `removed`, `not_yours`, …) with its
 *  sentence. Status 0: it couldn't be reached. */
export class CloudError extends Error {
  constructor(message: string, readonly status: number, readonly code: string | null) {
    super(message);
  }
}

/** A refusal's code and sentence from Hersir Cloud's answer: `{ "error": "removed", "message": "…" }` as Hersir Cloud (and
 *  the fake) send it, or `{ "error": { "code": …, "message": … } }`. */
export function refusalOf(body: unknown): { code: string | null; message: string } {
  const o = (body && typeof body === "object" ? body : {}) as { message?: unknown; error?: unknown; code?: unknown };
  const inner = (typeof o.error === "object" && o.error ? o.error : {}) as { message?: unknown; code?: unknown };
  const code = typeof o.error === "string" ? o.error : typeof inner.code === "string" ? inner.code : typeof o.code === "string" ? o.code : null;
  const message = typeof inner.message === "string" && inner.message ? inner.message : typeof o.message === "string" ? o.message : "";
  return { code: code || null, message };
}

/** Whether Hersir Cloud no longer takes this device's token: signed out, or removed on the account page. */
export const signedOut = (e: unknown): e is CloudError => e instanceof CloudError && e.status === 401;
