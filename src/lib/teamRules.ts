// HT-113: Settings → Team: the team rules, one short text per team that every Coordinator of the team and the Chief get with
// each turn, board check and look at a question (`gizai_core::team_rules`). At most 3,000 characters, counted as the backend
// counts them: in characters, of the text without blank lines or spaces around it.

/** The most characters team rules may have (`team_rules::MAX_CHARS`). */
export const TEAM_RULES_MAX = 3000;

/** Settings → Team's line under its title: one line of about 80 characters (SettingsTexts.test.ts). */
export const TEAM_RULES_TEXT = "Every Coordinator and the Chief get these rules with each turn and board check.";

/** The text as the backend keeps it (`team_rules::tidy`): Windows line ends as \n, without blank lines or spaces around it. */
export const tidyRules = (text: string): string => text.replace(/\r\n/g, "\n").trim();

/** Its length in characters, as the limit counts it. */
export const rulesChars = (text: string): number => [...tidyRules(text)].length;

/** `n` with a comma between each group of three digits, like 3,000. */
const thousands = (n: number): string => String(n).replace(/\B(?=(\d{3})+(?!\d))/g, ",");

/** The count under the text box: "1,234 of 3,000 characters". */
export const rulesCount = (text: string): string => `${thousands(rulesChars(text))} of ${thousands(TEAM_RULES_MAX)} characters`;

/** Why the text can't be saved, word for word as the backend refuses it (`team_rules::too_long`); null when it fits. */
export function rulesTooLong(text: string): string | null {
  const n = rulesChars(text);
  return n > TEAM_RULES_MAX ? `Team rules are at most ${thousands(TEAM_RULES_MAX)} characters, and this text has ${thousands(n)}: make it shorter.` : null;
}
