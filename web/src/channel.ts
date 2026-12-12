/**
 * Where a visitor came from (spec 13): the tag of the link they arrived by, `?ref=` or
 * `utm_source=`, kept in this tab only (sessionStorage) until they sign up, and sent with the
 * sign-up. Nothing else is read and nothing leaves the browser before then.
 */
const KEY = "oria.channel";
const COUNTED = "oria.visit-counted";

/** Keeps the first tag of this visit; a later link in the same tab does not replace it. */
export function rememberChannel(search: string = window.location.search): void {
  const query = new URLSearchParams(search);
  const tag = (query.get("ref") ?? query.get("utm_source") ?? "")
    .trim()
    .toLowerCase();
  if (!/^[a-z0-9_-]{1,40}$/.test(tag)) return;
  try {
    if (sessionStorage.getItem(KEY) === null) sessionStorage.setItem(KEY, tag);
  } catch {
    // Storage refused (a private window, say): the visit simply has no tag.
  }
}

/** The tag kept for this visit, if any. */
export function channel(): string | null {
  try {
    return sessionStorage.getItem(KEY);
  } catch {
    return null;
  }
}

/** The answers to "where did you hear about oria?"; the server keeps only these. */
export const HEARD_FROM = {
  search: "A web search",
  friend: "A friend or colleague",
  linkedin: "LinkedIn",
  social: "Another social site",
  school: "My school",
  news: "The news or a newsletter",
  other: "Somewhere else",
} as const;
export type HeardFrom = keyof typeof HEARD_FROM;

/**
 * Counts this visit to the first page for the owner's funnel (spec 13), once a tab: a count
 * and nothing else, no cookie, nothing about the visitor. A failure is not the visitor's
 * concern and is not shown.
 */
export function countVisit(): void {
  try {
    if (sessionStorage.getItem(COUNTED) !== null) return;
    sessionStorage.setItem(COUNTED, "1");
  } catch {
    return;
  }
  void fetch("/api/v1/visit", {
    method: "POST",
    credentials: "omit",
  }).catch(() => undefined);
}
