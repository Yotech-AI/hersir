// A count as the Changes view and the chat's blocks write it (1,234). Its own file, without lib/changes's
// @codemirror/merge, as Diffstat draws in the chat's blocks and the chat is in the start (HT-35).

/** `1234` → `1,234`. */
export const count = (n: number) => n.toLocaleString("en-GB");
