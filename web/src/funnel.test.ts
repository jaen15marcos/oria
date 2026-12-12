import { expect, it } from "vitest";
import type { Application, Stage } from "./api";
import { funnel, share } from "./funnel";

const one = (...stages: Stage[]): Application => ({
  id: stages.join("-"),
  title: "Analyst",
  employer: "Northwind",
  stage: stages[stages.length - 1] ?? "prepared",
  posting_open: true,
  sent_cv: null,
  history: stages.map((stage, day) => ({
    stage,
    at: `2026-12-${String(day + 1).padStart(2, "0")}T09:00:00Z`,
  })),
});

it("counts each application at every step up to the highest it reached", () => {
  expect(
    funnel([
      one("prepared"),
      one("prepared", "sent"),
      one("sent", "replied", "closed"),
      // Straight to an interview: it was replied to.
      one("sent", "interview"),
      // Closed after an offer: still an offer.
      one("sent", "replied", "interview", "offer", "closed"),
      // Moved back by mistake: the highest step stands.
      one("sent", "interview", "sent"),
      // Closed before it was sent: not an application sent.
      one("prepared", "closed"),
    ]),
  ).toEqual({ sent: 5, replied: 4, interview: 3, offer: 1 });
  expect(funnel([])).toEqual({ sent: 0, replied: 0, interview: 0, offer: 0 });
});

it("says the share only once there are five or more", () => {
  expect(share(0, 0)).toBe("0");
  expect(share(1, 4)).toBe("1 of 4");
  expect(share(2, 9)).toBe("2 of 9 (22%)");
});
