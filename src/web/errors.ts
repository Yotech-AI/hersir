// Hersir Cloud's refusals as the PWA reads them (GA-397): a 401 means this device's token no longer works (signed out, or
// removed on the account page), and the PWA goes back to signing in.

/** Hersir Cloud refused a call: its status and its error's code (`signed_out`, `removed`, `not_yours`, …) with its
 *  sentence. Status 0: it couldn't be reached. */
export class CloudError extends Error {
  constructor(message: string, readonly status: number, readonly code: string | null) {
    super(message);
  }
}

/** Whether Hersir Cloud no longer takes this device's token: signed out, or removed on the account page. */
export const signedOut = (e: unknown): e is CloudError => e instanceof CloudError && e.status === 401;
