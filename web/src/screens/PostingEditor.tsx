import { useEffect, useId, useState } from "react";
import {
  ApiError,
  EMPTY_POSTING,
  UNREACHABLE,
  employer,
  reference,
  type EmployerPosting,
  type PostingDetails,
  type PostingStatus,
  type RoleOption,
} from "../api";
import { Button, ButtonLink } from "../components/Button";
import { Skeleton } from "../components/Skeleton";
import { TextField } from "../components/TextField";
import { useToast } from "../components/Toast";
import { navigate } from "../router";
import { Frame } from "./Frame";
import { EMPLOYMENT, JobPosting, WORKPLACE } from "./JobPosting";
import "./Employer.css";
import "./Forms.css";

const LEVELS = [
  ["early", "Early career (up to 2 years)"],
  ["mid", "Mid-level (2 to 7 years)"],
  ["senior", "Senior (8 or more years, or leading people)"],
] as const;

const lines = (text: string) => text.split("\n");
/** The digits typed, as a number; none (letters only, or nothing) is no number, not 0. */
const number = (text: string) => {
  const digits = text.replace(/[^\d]/g, "");
  return digits === "" ? null : Number(digits);
};

function Area({
  label,
  value,
  onChange,
  rows = 4,
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  rows?: number;
}) {
  const id = useId();
  return (
    <div className="field">
      <label className="field-label" htmlFor={id}>
        {label}
      </label>
      <textarea
        id={id}
        className="field-input form-area"
        rows={rows}
        value={value}
        onChange={(event) => onChange(event.target.value)}
      />
    </div>
  );
}

/** A yes or no the employer has to give before publishing; unanswered until they do. */
type Answer = "unanswered" | "yes" | "no";
const answer = (value: boolean | null): Answer =>
  value === null ? "unanswered" : value ? "yes" : "no";
const said = (value: Answer): boolean | null =>
  value === "unanswered" ? null : value === "yes";

function Choice<T extends string>({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: T;
  options: Record<T, string>;
  onChange: (value: T) => void;
}) {
  const id = useId();
  return (
    <div className="field">
      <label className="field-label" htmlFor={id}>
        {label}
      </label>
      <select
        id={id}
        className="posting-select"
        value={value}
        onChange={(event) => onChange(event.target.value as T)}
      >
        {(Object.entries(options) as [T, string][]).map(([key, word]) => (
          <option key={key} value={key}>
            {word}
          </option>
        ))}
      </select>
    </div>
  );
}

/**
 * Writing a role: a new one for `company`, or the posting `id`. A draft can be saved half
 * written; the server says what it still needs before it can be published. The preview is
 * the page candidates will see.
 */
export function PostingEditor({
  id,
  company,
  features,
}: {
  id?: string;
  company?: string;
  features: string[];
}) {
  const [posting, setPosting] = useState<EmployerPosting>();
  const [details, setDetails] = useState<PostingDetails>(EMPTY_POSTING);
  const [roles, setRoles] = useState<RoleOption[]>([]);
  const [loaded, setLoaded] = useState(id === undefined);
  const [problem, setProblem] = useState<string>();
  const [preview, setPreview] = useState(false);
  const [reach, setReach] = useState<string>();
  const toast = useToast();

  const fail = (error: unknown) =>
    setProblem(error instanceof ApiError ? error.message : UNREACHABLE);

  useEffect(() => {
    let current = true;
    reference
      .roles()
      .then((found) => current && setRoles(found.roles))
      .catch(() => undefined);
    if (id !== undefined) {
      employer
        .posting(id)
        .then((found) => {
          if (!current) return;
          setPosting(found);
          setDetails({ ...EMPTY_POSTING, ...found.details });
          setLoaded(true);
        })
        .catch((error: unknown) => {
          if (!current) return;
          fail(error);
          setLoaded(true);
        });
    }
    return () => {
      current = false;
    };
  }, [id]);

  const set = <K extends keyof PostingDetails>(
    key: K,
    value: PostingDetails[K],
  ) => setDetails((now) => ({ ...now, [key]: value }));
  const tick = (list: "roles" | "levels", value: string, on: boolean) =>
    setDetails((now) => ({
      ...now,
      audience: {
        ...now.audience,
        [list]: on
          ? [...now.audience[list], value]
          : (now.audience[list] as string[]).filter((one) => one !== value),
      },
    }));

  /** Keeps the posting as written and answers it, or undefined when it was refused. */
  async function save(): Promise<EmployerPosting | undefined> {
    setProblem(undefined);
    const tidy: PostingDetails = {
      ...details,
      responsibilities: details.responsibilities.filter((line) => line.trim()),
      required: details.required.filter((line) => line.trim()),
      preferred: details.preferred.filter((line) => line.trim()),
      skills: details.skills.filter((line) => line.trim()),
      certifications: details.certifications.filter((line) => line.trim()),
      questions: details.questions.filter((line) => line.trim()),
    };
    try {
      const kept = posting
        ? await employer.savePosting(posting.id, tidy)
        : await employer.createPosting(company as string, tidy);
      setPosting(kept);
      if (!posting)
        window.history.replaceState(null, "", `/employer/postings/${kept.id}`);
      void employer
        .reach(kept.id)
        .then(setReach)
        .catch(() => undefined);
      return kept;
    } catch (error) {
      fail(error);
      return undefined;
    }
  }

  async function move(to: PostingStatus, done: string) {
    const kept = await save();
    if (!kept) return;
    if (to === "published" && kept.problems.length > 0) {
      setProblem(
        "This role is not complete yet: see what it still needs below.",
      );
      return;
    }
    try {
      setPosting(await employer.setStatus(kept.id, to));
      toast({ message: done });
      navigate("/employer");
    } catch (error) {
      fail(error);
    }
  }

  const status = posting?.status ?? "draft";
  const title = id === undefined && !posting ? "A new role" : "Edit the role";
  if (!loaded) {
    return (
      <Frame title={title} current="/employer" features={features}>
        <Skeleton label="Opening the role" rows={3} />
      </Frame>
    );
  }
  if (id !== undefined && !posting) {
    return (
      <Frame title="Edit the role" current="/employer" features={features}>
        <p className="home-problem" role="alert">
          {problem ?? "This role could not be opened."}
        </p>
        <ButtonLink variant="secondary" to="/employer">
          Back to your roles
        </ButtonLink>
      </Frame>
    );
  }
  if (preview) {
    return (
      <Frame
        title={details.title || "Untitled role"}
        current="/employer"
        features={features}
      >
        <p className="note-text" role="status">
          This is the page candidates will see.
        </p>
        <JobPosting
          details={details}
          company={{
            name: "your company",
            description: null,
            website: null,
            verified: true,
          }}
        />
        <div className="form-actions">
          <Button variant="secondary" onClick={() => setPreview(false)}>
            Back to editing
          </Button>
        </div>
      </Frame>
    );
  }
  return (
    <Frame title={title} current="/employer" features={features}>
      <form
        className="form"
        aria-label="The role"
        onSubmit={(event) => {
          event.preventDefault();
          void save().then(
            (kept) =>
              kept &&
              toast({
                message:
                  status === "published"
                    ? "Saved. Candidates see the change now."
                    : "Draft saved.",
              }),
          );
        }}
      >
        {problem && (
          <p className="home-problem" role="alert">
            {problem}
          </p>
        )}
        <fieldset className="form-group">
          <legend className="part-heading">The role</legend>
          <TextField
            label="Job title"
            value={details.title}
            onChange={(value) => set("title", value)}
          />
          <TextField
            label="Department"
            value={details.department}
            onChange={(value) => set("department", value)}
          />
          <div className="form-pair">
            <Choice
              label="Employment type"
              value={details.employment_type}
              options={EMPLOYMENT}
              onChange={(value) => set("employment_type", value)}
            />
            <Choice
              label="Workplace"
              value={details.workplace}
              options={WORKPLACE}
              onChange={(value) => set("workplace", value)}
            />
          </div>
          <div className="form-pair">
            <TextField
              label="City and province"
              value={details.location}
              onChange={(value) => set("location", value)}
            />
            <TextField
              label="Openings"
              inputMode="numeric"
              value={String(details.vacancies)}
              onChange={(value) => set("vacancies", number(value) ?? 0)}
            />
          </div>
        </fieldset>

        <fieldset className="form-group">
          <legend className="part-heading">What the work is</legend>
          <Area
            label="The role in a few sentences"
            rows={5}
            value={details.overview}
            onChange={(value) => set("overview", value)}
          />
          <Area
            label="What the person will do, one line each"
            value={details.responsibilities.join("\n")}
            onChange={(value) => set("responsibilities", lines(value))}
          />
          <Area
            label="What the role requires, one line each"
            value={details.required.join("\n")}
            onChange={(value) => set("required", lines(value))}
          />
          <Area
            label="Good to have, one line each"
            rows={3}
            value={details.preferred.join("\n")}
            onChange={(value) => set("preferred", lines(value))}
          />
          <Area
            label="Skills, one line each"
            rows={3}
            value={details.skills.join("\n")}
            onChange={(value) => set("skills", lines(value))}
          />
          <div className="form-pair">
            <TextField
              label="Years of experience, at least"
              inputMode="numeric"
              value={
                details.min_years === null ? "" : String(details.min_years)
              }
              onChange={(value) => set("min_years", number(value))}
            />
            <TextField
              label="Education"
              value={details.education}
              onChange={(value) => set("education", value)}
            />
          </div>
          <Area
            label="Certifications, one line each"
            rows={2}
            value={details.certifications.join("\n")}
            onChange={(value) => set("certifications", lines(value))}
          />
        </fieldset>

        <fieldset className="form-group">
          <legend className="part-heading">Pay and benefits</legend>
          <div className="form-pair">
            <TextField
              label="Pay for a year, from"
              inputMode="numeric"
              value={details.pay_min === null ? "" : String(details.pay_min)}
              onChange={(value) => set("pay_min", number(value))}
            />
            <TextField
              label="Pay for a year, to"
              inputMode="numeric"
              value={details.pay_max === null ? "" : String(details.pay_max)}
              onChange={(value) => set("pay_max", number(value))}
            />
          </div>
          <Choice
            label="Currency"
            value={details.currency}
            options={{ CAD: "Canadian dollars", USD: "US dollars" }}
            onChange={(value) => set("currency", value)}
          />
          <Area
            label="Benefits"
            rows={3}
            value={details.benefits}
            onChange={(value) => set("benefits", value)}
          />
        </fieldset>

        <fieldset className="form-group">
          <legend className="part-heading">What candidates are told</legend>
          <p className="note-text">
            Every posting says both, as Ontario requires of public postings.
          </p>
          <Choice
            label="Is this for a role open now?"
            value={answer(details.existing_vacancy)}
            options={{
              unanswered: "Choose one",
              yes: "Yes, a role open now",
              no: "No, gathering people for roles to come",
            }}
            onChange={(value) => set("existing_vacancy", said(value))}
          />
          <Choice
            label="Do you use AI to screen, assess or select applicants?"
            value={answer(details.uses_ai)}
            options={{ unanswered: "Choose one", yes: "Yes", no: "No" }}
            onChange={(value) => set("uses_ai", said(value))}
          />
        </fieldset>

        <fieldset className="form-group">
          <legend className="part-heading">How to apply</legend>
          <p className="note-text">
            Applications go to you, where you say. oria sends nothing on a
            candidate&apos;s behalf.
          </p>
          <Choice
            label="Applications are taken"
            value={details.apply_by}
            options={{ link: "On a page of ours", email: "By email" }}
            onChange={(value) => set("apply_by", value)}
          />
          <TextField
            label={
              details.apply_by === "link"
                ? "Link to apply (https://)"
                : "Address to send applications to"
            }
            value={details.apply_to}
            onChange={(value) => set("apply_to", value)}
          />
          <TextField
            label="Last day to apply (year-month-day)"
            value={details.deadline ?? ""}
            onChange={(value) =>
              set("deadline", value.trim() === "" ? null : value.trim())
            }
            placeholder="2027-01-31"
          />
          <Area
            label="Questions you will ask applicants, one line each"
            rows={3}
            value={details.questions.join("\n")}
            onChange={(value) => set("questions", lines(value))}
          />
          <Area
            label="Instructions for applying"
            rows={3}
            value={details.instructions}
            onChange={(value) => set("instructions", value)}
          />
          <TextField
            label="Contact for questions"
            value={details.contact}
            onChange={(value) => set("contact", value)}
          />
        </fieldset>

        <fieldset className="form-group">
          <legend className="part-heading">Who should see it</legend>
          <p className="note-text">
            A role is shown to people by the kind of work they do, their level
            and the place. Nothing else about a person can be used: not age,
            origin, sex, family, disability, religion or citizenship.
          </p>
          <fieldset className="posting-ticks">
            <legend className="field-label">Kind of role (up to five)</legend>
            {roles.map((role) => (
              <label key={role.id}>
                <input
                  type="checkbox"
                  checked={details.audience.roles.includes(role.id)}
                  onChange={(event) =>
                    tick("roles", role.id, event.target.checked)
                  }
                />
                {role.label}
              </label>
            ))}
          </fieldset>
          <fieldset className="posting-ticks">
            <legend className="field-label">
              Level of experience (none ticked means any)
            </legend>
            {LEVELS.map(([key, word]) => (
              <label key={key}>
                <input
                  type="checkbox"
                  checked={details.audience.levels.includes(key)}
                  onChange={(event) =>
                    tick("levels", key, event.target.checked)
                  }
                />
                {word}
              </label>
            ))}
          </fieldset>
          {reach && (
            <p className="note-text" role="status">
              {reach} have said this is the kind of work, level and place they
              want. A count only: you never see who.
            </p>
          )}
        </fieldset>

        {posting && posting.problems.length > 0 && (
          <section aria-label="Before it can be published">
            <h2 className="part-heading">Before it can be published</h2>
            <ul className="posting-todo">
              {posting.problems.map((found) => (
                <li key={found.field + found.message}>{found.message}</li>
              ))}
            </ul>
          </section>
        )}
        {posting && posting.cautions.length > 0 && (
          <section aria-label="Wording to think again about">
            <h2 className="part-heading">Wording to think again about</h2>
            <ul className="posting-todo">
              {posting.cautions.map((found) => (
                <li key={found.phrase}>
                  &quot;{found.phrase}&quot;: {found.why}
                </li>
              ))}
            </ul>
          </section>
        )}

        <div className="form-actions">
          <Button
            variant={status === "published" ? "primary" : "secondary"}
            type="submit"
          >
            {status === "published" ? "Save" : "Save draft"}
          </Button>
          <Button variant="secondary" onClick={() => setPreview(true)}>
            Preview
          </Button>
          {status !== "published" && (
            <Button
              variant="primary"
              onClick={() =>
                void move("published", "Published. It is on the board now.")
              }
            >
              {status === "closed" ? "Renew" : "Publish"}
            </Button>
          )}
          {status === "published" && (
            <Button
              variant="plain"
              onClick={() =>
                void move("paused", "Paused. It is off the board.")
              }
            >
              Pause
            </Button>
          )}
          {status !== "draft" && status !== "closed" && (
            <Button
              variant="plain"
              destructive
              onClick={() =>
                void move("closed", "Closed. It is off the board.")
              }
            >
              Close
            </Button>
          )}
        </div>
      </form>
    </Frame>
  );
}
