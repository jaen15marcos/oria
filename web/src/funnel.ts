import type { Application, Stage } from "./api";

/** The steps an application climbs, in order. "Closed" ends one at any step. */
const CLIMB: Stage[] = ["sent", "replied", "interview", "offer"];

/**
 * How far each of the person's applications got, from the dates of its changes (spec 3.9:
 * the funnel, with the person's own rates). An application counts at every step up to the
 * highest it reached, so one that went from Applied straight to Interview also counts as
 * replied, and one closed after an interview still counts as an interview.
 */
export function funnel(list: Application[]): {
  sent: number;
  replied: number;
  interview: number;
  offer: number;
} {
  const reached = (one: Application, step: Stage) =>
    one.history.some(
      (change) =>
        CLIMB.indexOf(change.stage) >= CLIMB.indexOf(step) &&
        CLIMB.includes(change.stage),
    );
  const count = (step: Stage) =>
    list.filter((one) => reached(one, step)).length;
  return {
    sent: count("sent"),
    replied: count("replied"),
    interview: count("interview"),
    offer: count("offer"),
  };
}

/** "2 of 9 (22%)": the count always, the share only once there are enough to mean it. */
export function share(part: number, whole: number): string {
  if (whole === 0) return "0";
  const said = `${part} of ${whole}`;
  return whole < 5 ? said : `${said} (${Math.round((part / whole) * 100)}%)`;
}
