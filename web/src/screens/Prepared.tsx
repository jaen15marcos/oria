import { type FormEvent, useEffect, useId, useRef, useState } from "react";
import {
  ApiError,
  UNREACHABLE,
  ownCv,
  prepared as preparedApi,
  type CvContact,
  type Prepared as Shown,
  type PreparedLine,
} from "../api";
import { Button } from "../components/Button";
import { Skeleton } from "../components/Skeleton";
import { Link, navigate } from "../router";
import { Frame } from "./Frame";
import "../cv/CvSheet.css";
import "./Forms.css";
import "./Prepared.css";

/** How often a CV being written is looked at again. */
export const POLL_MS = 2000;

const said = (error: unknown) =>
  error instanceof ApiError ? error.message : UNREACHABLE;

/**
 * A CV written for one of the person's matches (spec 3.7, step 36): each line beside the line
 * of their own CV it rests on, the lines worded for this role marked. They may change a line,
 * but only to what their CV says, and approve the whole. Nothing is sent from here.
 */
export function Prepared({
  job,
  features,
}: {
  job: string;
  features: string[];
}) {
  const [shown, setShown] = useState<Shown>();
  const [problem, setProblem] = useState<string>();
  // Raised to ask again: for one that failed, or one written for answers since changed.
  const [asked, setAsked] = useState(0);

  useEffect(() => {
    let current = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const look = async (first: boolean) => {
      try {
        const next = first
          ? await preparedApi.ask(job)
          : await preparedApi.get(job);
        if (!current) return;
        setProblem(undefined);
        setShown(next.prepared);
        if (
          next.prepared.status === "queued" ||
          next.prepared.status === "writing"
        )
          timer = setTimeout(() => void look(false), POLL_MS);
      } catch (error) {
        if (current) setProblem(said(error));
      }
    };
    void look(true);
    return () => {
      current = false;
      if (timer) clearTimeout(timer);
    };
  }, [job, asked]);

  return (
    <Frame title="A CV for this role" current="/" features={features}>
      {shown && (
        <p className="lead-text">
          {shown.role.title} at {shown.role.employer}
        </p>
      )}
      {problem && (
        <p className="home-problem" role="alert">
          {problem}
        </p>
      )}
      {!shown ? (
        !problem && <Skeleton label="Loading your CV for this role" rows={4} />
      ) : shown.status === "queued" || shown.status === "writing" ? (
        <p className="prepared-waiting" role="status">
          Writing it from your CV. This takes about a minute, and this page
          shows it when it is ready.
        </p>
      ) : shown.status === "failed" ? (
        <div className="prepared-failed">
          <p role="alert">{shown.problem}</p>
          <div className="form-actions">
            <Button variant="primary" onClick={() => setAsked(asked + 1)}>
              Ask again
            </Button>
            <Link className="button button-plain" to="/cv">
              See your own CV
            </Link>
          </div>
        </div>
      ) : (
        <ChangeView
          job={job}
          shown={shown}
          onShown={setShown}
          onAskAgain={() => setAsked(asked + 1)}
        />
      )}
    </Frame>
  );
}

/** The written CV, section by section, each line beside the line of the CV it rests on. */
function ChangeView({
  job,
  shown,
  onShown,
  onAskAgain,
}: {
  job: string;
  shown: Shown;
  onShown: (next: Shown) => void;
  onAskAgain: () => void;
}) {
  const [editing, setEditing] = useState<number>();
  const [problem, setProblem] = useState<string>();
  const lines = shown.lines ?? [];
  const unsourced = lines.some((line) => line.from.length === 0);
  const sections: { heading: string; lines: [PreparedLine, number][] }[] = [];
  lines.forEach((line, n) => {
    const last = sections.at(-1);
    if (last?.heading === line.heading) last.lines.push([line, n]);
    else sections.push({ heading: line.heading, lines: [[line, n]] });
  });

  async function approve() {
    setProblem(undefined);
    try {
      onShown((await preparedApi.approve(job)).prepared);
    } catch (error) {
      setProblem(said(error));
    }
  }

  return (
    <div className="prepared">
      <p className="note-text">
        Every line comes from your CV. A line marked Changed is worded for this
        role; the line of your CV it rests on is beside it.
      </p>
      {!shown.current && (
        <div className="prepared-failed">
          <p role="status">
            Your answers or your CV changed since this was written.
          </p>
          <div className="form-actions">
            <Button variant="secondary" onClick={onAskAgain}>
              Write a new one
            </Button>
          </div>
        </div>
      )}
      {sections.map((section) => (
        <section
          key={`${section.heading}-${section.lines[0]?.[1]}`}
          className="prepared-section"
        >
          <h2 className="part-heading">{section.heading}</h2>
          <ul className="prepared-lines">
            {section.lines.map(([line, n]) => (
              <li
                key={n}
                className={`prepared-line${line.changed ? " prepared-changed" : ""}`}
              >
                {editing === n ? (
                  <LineEditor
                    line={line}
                    onCancel={() => setEditing(undefined)}
                    onSave={async (text) => {
                      onShown(
                        (await preparedApi.editLine(job, n, text)).prepared,
                      );
                      setEditing(undefined);
                    }}
                  />
                ) : (
                  <div className="prepared-tailored">
                    {line.changed && (
                      <span className="prepared-mark">Changed</span>
                    )}
                    <p>{line.text}</p>
                    {shown.current && (
                      <Button
                        variant="plain"
                        aria-label={`Change this line: ${line.text}`}
                        onClick={() => {
                          setProblem(undefined);
                          setEditing(n);
                        }}
                      >
                        Change
                      </Button>
                    )}
                  </div>
                )}
                <div className="prepared-original">
                  <span className="prepared-label">Your CV</span>
                  {line.from.length > 0 ? (
                    line.from.map((text) => <p key={text}>{text}</p>)
                  ) : (
                    <p className="prepared-missing">
                      Not tied to a line of your CV
                    </p>
                  )}
                </div>
              </li>
            ))}
          </ul>
        </section>
      ))}
      {problem && (
        <p className="home-problem" role="alert">
          {problem}
        </p>
      )}
      <div className="prepared-approve">
        {shown.approved ? (
          <Kit job={job} shown={shown} sections={sections} onShown={onShown} />
        ) : (
          <>
            <Button
              variant="primary"
              disabled={unsourced || !shown.current}
              onClick={() => void approve()}
            >
              Approve this CV
            </Button>
            {unsourced && (
              <p className="note-text">
                A line is not tied to your CV. Change it before approving.
              </p>
            )}
          </>
        )}
      </div>
    </div>
  );
}

/**
 * The apply kit (step 38): the approved CV to print or save, where to apply, and a way to
 * say it was sent. oria sends nothing: the person sends it, and says so.
 */
function Kit({
  job,
  shown,
  sections,
  onShown,
}: {
  job: string;
  shown: Shown;
  sections: { heading: string; lines: [PreparedLine, number][] }[];
  onShown: (next: Shown) => void;
}) {
  const heading = useId();
  const [contact, setContact] = useState<CvContact>();
  const [problem, setProblem] = useState<string>();
  const [busy, setBusy] = useState(false);
  const { apply_at: at, employer } = shown.role;

  // The name and contact details that head the person's own CV head this one too.
  useEffect(() => {
    let current = true;
    ownCv
      .get()
      .then((cv) => current && setContact(cv.contact))
      .catch(() => undefined);
    return () => {
      current = false;
    };
  }, []);

  async function sent() {
    setBusy(true);
    setProblem(undefined);
    try {
      onShown((await preparedApi.sent(job)).prepared);
    } catch (error) {
      setProblem(said(error));
    } finally {
      setBusy(false);
    }
  }

  const details = contact
    ? [contact.email, contact.phone, contact.location, contact.link].filter(
        Boolean,
      )
    : [];
  return (
    <section className="prepared-kit" aria-labelledby={heading}>
      <h2 className="part-heading" id={heading}>
        Approved. Send it yourself
      </h2>
      <p className="note-text">
        oria sends nothing on your behalf. These are the three steps.
      </p>
      <ol className="prepared-kit-steps">
        <li>
          <Button variant="secondary" onClick={() => window.print()}>
            Print or save as PDF
          </Button>
        </li>
        {at && (
          <li>
            {at.startsWith("/") ? (
              <Link className="button button-secondary" to={at}>
                Apply on {employer}&apos;s page
              </Link>
            ) : (
              <a
                className="button button-secondary"
                href={at}
                target="_blank"
                rel="noopener noreferrer"
              >
                Apply on {employer}&apos;s site
              </a>
            )}
          </li>
        )}
        <li>
          {shown.sent ? (
            <p role="status" className="prepared-approved">
              You sent this CV. It is with your applications.{" "}
              <Button variant="plain" onClick={() => navigate("/applications")}>
                See your applications
              </Button>
            </p>
          ) : (
            <Button
              variant="primary"
              disabled={busy}
              onClick={() => void sent()}
            >
              I sent it
            </Button>
          )}
        </li>
      </ol>
      {problem && (
        <p className="home-problem" role="alert">
          {problem}
        </p>
      )}
      {/* What is printed: one column, real text, standard headings (spec 3.7), on the
          paper of the Plain format. Shown only when printing. */}
      <div className="prepared-print cv-page">
        <div className="cv">
          <article
            className="cv-body cv-plain"
            aria-label="Your CV for this role"
          >
            <header className="cv-head">
              {contact?.name && <h2 className="cv-name">{contact.name}</h2>}
              {details.length > 0 && (
                <p className="cv-contact">
                  {details.map((detail) => (
                    <span key={detail}>{detail}</span>
                  ))}
                </p>
              )}
            </header>
            {sections.map((section) => (
              <section
                key={`${section.heading}-${section.lines[0]?.[1]}`}
                className="cv-section"
              >
                <h3 className="cv-heading">{section.heading}</h3>
                <ul className="cv-lines">
                  {section.lines.map(([line, n]) => (
                    <li key={n}>{line.text}</li>
                  ))}
                </ul>
              </section>
            ))}
          </article>
        </div>
      </div>
    </section>
  );
}

/** One line in the person's own words: kept only if their CV says it. */
function LineEditor({
  line,
  onSave,
  onCancel,
}: {
  line: PreparedLine;
  onSave: (text: string) => Promise<void>;
  onCancel: () => void;
}) {
  const id = useId();
  const [draft, setDraft] = useState(line.text);
  const [problem, setProblem] = useState<string>();
  const [saving, setSaving] = useState(false);
  const field = useRef<HTMLTextAreaElement>(null);

  // Pressing "Change" puts the person in the line's field.
  useEffect(() => field.current?.focus(), []);

  async function save(event: FormEvent) {
    event.preventDefault();
    setSaving(true);
    setProblem(undefined);
    try {
      await onSave(draft);
    } catch (error) {
      setProblem(said(error));
      setSaving(false);
    }
  }

  return (
    <form className="prepared-tailored" onSubmit={(event) => void save(event)}>
      <div className="field">
        <label className="field-label" htmlFor={id}>
          This line, in your words
        </label>
        <textarea
          id={id}
          className="field-input form-area"
          rows={3}
          value={draft}
          ref={field}
          aria-describedby={problem ? `${id}-problem` : undefined}
          onChange={(event) => setDraft(event.target.value)}
        />
      </div>
      {problem && (
        <p id={`${id}-problem`} className="home-problem" role="alert">
          {problem}
        </p>
      )}
      <div className="form-actions">
        <Button variant="secondary" type="submit" disabled={saving}>
          Save
        </Button>
        <Button variant="plain" onClick={onCancel}>
          Cancel
        </Button>
      </div>
    </form>
  );
}
