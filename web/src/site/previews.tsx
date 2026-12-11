import type { ReactNode } from "react";
import type { Match } from "../api";
import { Button } from "../components/Button";
import {
  GroupedList,
  GroupedListRow,
  GroupedListSwitch,
} from "../components/GroupedList";
import { QuestionCard } from "../components/QuestionCard";
import { TextField } from "../components/TextField";
import { MatchList } from "../screens/MatchList";
import { CvStages } from "../screens/Onboarding";
import "./previews.css";

/*
 * The pictures of the site are the product itself: its own components, drawn with example
 * data. So a picture can never show a screen the product does not have. The employers and
 * the person are invented; nothing here is a real posting.
 */
const EXAMPLE_EMAIL = "ada@example.ca";

export const EXAMPLE_MATCHES: Match[] = [
  {
    id: "example-1",
    title: "Senior Financial Analyst",
    employer: "Fernhill Credit Union",
    location: "Halifax, NS",
    remote: false,
    url: "/sign-up",
    pay_min: 88000,
    pay_max: 104000,
    posted_on: null,
    saved: false,
    reason:
      "Your four years of month\u2011end reporting, and the forecast model you built, are what this team asks for first.",
  },
  {
    id: "example-2",
    title: "Data Analyst, Operations",
    employer: "Lakeshore Freight",
    location: "",
    remote: true,
    url: "/sign-up",
    pay_min: 78000,
    pay_max: 92000,
    posted_on: null,
    saved: false,
    reason:
      "Your SQL and Power BI work on delivery times is the day-to-day of this role.",
  },
  {
    id: "example-3",
    title: "Staff Accountant",
    employer: "Alder and Birch Outfitters",
    location: "Calgary, AB",
    remote: false,
    url: "/sign-up",
    pay_min: 68000,
    pay_max: 76000,
    posted_on: null,
    saved: false,
    reason:
      "You have closed the books for a retailer of this size, in the system they use.",
  },
];

const nothing = () => undefined;

/**
 * A picture made of live components. To assistive technology it is one image with a
 * description; nothing inside it takes focus or a click.
 */
export function Preview({
  label,
  children,
}: {
  label: string;
  children: ReactNode;
}) {
  return (
    <div className="preview theme-light" role="img" aria-label={label}>
      <div className="preview-screen" inert>
        {children}
      </div>
    </div>
  );
}

/** The matches screen, with `count` example roles. */
export function MatchesPreview({ count = 3 }: { count?: number }) {
  return (
    <Preview
      label={`An example of the matches screen: ${count} roles, each with the reason it fits.`}
    >
      <p className="preview-title">Your matches</p>
      <MatchList
        matches={EXAMPLE_MATCHES.slice(0, count)}
        label="Example roles"
        onMark={nothing}
      />
    </Preview>
  );
}

/** One of the ten questions, answered. */
export function QuestionPreview() {
  return (
    <Preview label="An example of a question: where do you want to work? Remote within Canada is chosen.">
      <QuestionCard
        step={5}
        level={3}
        question="Where do you want to work?"
        lead="We look at roles in Canada only."
        options={[
          { value: "city", label: "In a city, on-site or hybrid" },
          { value: "remote", label: "Remote within Canada" },
          { value: "both", label: "Both" },
        ]}
        value="remote"
        onChange={nothing}
        onContinue={nothing}
      />
    </Preview>
  );
}

/** A CV being read, stage by stage. */
export function CvPreview() {
  return (
    <Preview label="An example of a CV being read: received, opened, and now reading the experience in it.">
      <div className="question">
        <p className="question-heading">
          <span className="question-text">Reading your CV</span>
        </p>
        <CvStages at={2} />
      </div>
    </Preview>
  );
}

/** The data rows of the settings. */
export function DownloadPreview() {
  return (
    <Preview label="An example of the settings: a switch for emails and a row that downloads your data.">
      <GroupedList
        header="Emails"
        level={3}
        footer="A summary every two weeks while you use the app."
      >
        <GroupedListSwitch title="Email me" checked onChange={nothing} />
      </GroupedList>
      <GroupedList
        header="Your data"
        level={3}
        footer="Everything held about you, as one file."
      >
        <GroupedListRow title="Download my data" href="/sign-up" download />
      </GroupedList>
    </Preview>
  );
}

/** The confirmation that deletes an account. */
export function DeletePreview() {
  return (
    <Preview label="An example of deleting an account: the email address is typed to confirm.">
      <div className="preview-stack">
        <p className="preview-title">Delete account</p>
        <p>
          This deletes your account, your CV and your matches. It cannot be
          undone.
        </p>
        <TextField
          label={`Type ${EXAMPLE_EMAIL} to confirm`}
          value={EXAMPLE_EMAIL}
          onChange={nothing}
        />
        <Button variant="secondary" destructive>
          Delete my account
        </Button>
      </div>
    </Preview>
  );
}
