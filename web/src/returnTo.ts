/**
 * Where to go after signing in, for the one link that is opened signed out and must not be
 * lost: a colleague's invitation to act for a company. Kept for this tab only, and only for a
 * path of that shape, so it cannot send anyone elsewhere.
 */
const KEY = "oria.after-sign-in";
const JOIN = /^\/employer\/join\/[\w-]+$/;

/** Keeps `path` if it is an invitation. */
export function keepReturn(path: string): void {
  if (!JOIN.test(path)) return;
  try {
    sessionStorage.setItem(KEY, path);
  } catch {
    // Storage refused: the person opens the link again after signing in.
  }
}

/** The invitation kept for after sign-in, once: reading it forgets it. */
export function takeReturn(): string | undefined {
  try {
    const path = sessionStorage.getItem(KEY);
    sessionStorage.removeItem(KEY);
    return path !== null && JOIN.test(path) ? path : undefined;
  } catch {
    return undefined;
  }
}
