import { Check, ChevronLeft, X } from "lucide-react";
import { motion, useReducedMotion } from "motion/react";
import { useEffect, useRef, useState } from "react";
import {
  ApiError,
  UNREACHABLE,
  cv as cvApi,
  matches as matchesApi,
  type Match,
  profile as profileApi,
  type CvState,
  reference,
  type CityOption,
  type Profile,
  type ProfileState,
  type RoleOption,
} from "../api";
import { Button } from "../components/Button";
import { QuestionCard, type QuestionOption } from "../components/QuestionCard";
import { SearchablePicker } from "../components/SearchablePicker";
import { TextField } from "../components/TextField";
import { MatchList } from "./MatchList";
import "./Onboarding.css";

/** Saves one answer; resolves to whether it was stored. */
/** Stores the answer to the question on screen; false when it could not be stored. */
export type Save = (body: Record<string, unknown>) => Promise<boolean>;

type StepProps = {
  profile: Profile;
  save: Save;
  busy: boolean;
  /** Called once a CV is accepted (question 10). */
  sent: () => Promise<void>;
  /** The question is being changed later, from the settings, not asked in the flow. */
  editing?: boolean;
};

/*
 * The questions answered with one of three fixed options. The settings name a person's
 * answers with the same words.
 */
export const SEARCH_STAGES = [
  { value: "now", label: "Applying now" },
  { value: "selective", label: "Open but selective" },
  { value: "later", label: "Planning ahead" },
];
export const WORK_STATUSES = [
  { value: "citizen_pr", label: "Citizen or permanent resident" },
  { value: "work_permit", label: "Work permit" },
  { value: "needs_sponsorship", label: "Would need sponsorship" },
];
export const EXPERIENCE_LEVELS = [
  { value: "early", label: "Student or under 2 years" },
  { value: "mid", label: "2 to 7 years" },
  { value: "senior", label: "8 or more, or leading people" },
];
export const AGENT_MODES = [
  { value: "copilot", label: "Prepare each one and I approve" },
  { value: "autopilot", label: "Apply for me within my rules" },
  { value: "later", label: "Decide later" },
];
export const WEEKLY_APPLICATIONS = [
  { value: "5", label: "Up to 5" },
  { value: "15", label: "Up to 15" },
  { value: "25", label: "Up to 25" },
];

const TOTAL = 10;

/** The ten questions of spec 3.2, one per screen, with the behaviour of spec 3.3. */
export function Onboarding({
  initial,
  onDone,
}: {
  initial: ProfileState;
  onDone: (state: ProfileState) => void;
}) {
  const [state, setState] = useState(initial);
  const [step, setStep] = useState(Math.min(initial.next_step, TOTAL));
  const [done, setDone] = useState(false);
  const [reading, setReading] = useState(false);
  const [read, setRead] = useState<CvState>();
  const [fitting, setFitting] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string>();

  const save: Save = async (body) => {
    setBusy(true);
    setProblem(undefined);
    try {
      const next = await profileApi.answer(step, body);
      setState(next);
      if (next.profile.roles.length > 0) {
        // "Give, then take": how many open roles fit so far (spec 3.3).
        matchesApi
          .preview()
          .then((preview) => setFitting(preview.count))
          .catch(() => undefined);
      }
      if (next.profile.complete && step === TOTAL) setDone(true);
      else setStep(Math.min(step + 1, next.next_step, TOTAL));
      return true;
    } catch (error) {
      setProblem(error instanceof ApiError ? error.message : UNREACHABLE);
      return false;
    } finally {
      setBusy(false);
    }
  };

  /** A CV was accepted: the profile may now be complete; follow the reading. */
  const sent = async () => {
    try {
      setState(await profileApi.get());
    } catch {
      // The reading screen below says what it can; the profile is fetched again later.
    }
    setReading(true);
  };

  const props = { profile: state.profile, save, busy, sent };
  return (
    <main className="onboarding">
      <div className="onboarding-column">
        {/* Always there, so the card stands at one height on every screen of the flow;
            it holds Back while a question shows. */}
        <div className="onboarding-bar">
          {!done && !reading && step > 1 && (
            <Button
              variant="plain"
              disabled={busy}
              onClick={() => {
                setProblem(undefined);
                setStep(step - 1);
              }}
            >
              <ChevronLeft aria-hidden="true" />
              Back
            </Button>
          )}
        </div>
        {done ? (
          <Done read={read} onContinue={() => onDone(state)} />
        ) : reading ? (
          <Reading
            onSettled={(settled) => {
              setRead(settled);
              setDone(true);
            }}
          />
        ) : (
          <>
            <QuestionStep key={step} step={step} {...props} />
            {/* "Give, then take" (spec 3.3), under the card and only when there is good
                news: a count of zero mid-way only discourages. */}
            <p className="onboarding-fitting" aria-live="polite">
              {fitting !== null && fitting > 0 && step > 3
                ? fitting === 1
                  ? "1 open role fits so far."
                  : `${fitting} open roles fit so far.`
                : ""}
            </p>
          </>
        )}
        {problem && (
          <p className="onboarding-problem" role="alert">
            {problem}
          </p>
        )}
      </div>
    </main>
  );
}

/**
 * One of the ten questions, by its number. The flow shows them in turn; the settings show
 * one (`editing`), with the words about the flow ("ten quick questions", "two left") left
 * out.
 */
export function QuestionStep({ step, ...props }: StepProps & { step: number }) {
  const { profile, editing } = props;
  switch (step) {
    case 1:
      return (
        <Choice
          {...props}
          step={1}
          question="Where are you in your search?"
          lead={
            editing
              ? "This sets how often we look."
              : "Ten quick questions, about two minutes. This sets how often we look."
          }
          options={SEARCH_STAGES}
          initial={profile.search_stage}
          body={(value) => ({ value })}
        />
      );
    case 2:
      return (
        <Choice
          {...props}
          step={2}
          question="What is your work status in Canada?"
          lead="So we leave out roles you can't take."
          options={WORK_STATUSES}
          initial={profile.work_status}
          body={(value) => ({ value })}
        />
      );
    case 3:
      return <Roles {...props} />;
    case 4:
      return (
        <Choice
          {...props}
          step={4}
          question="How much experience?"
          lead="So you see roles at your level, not above or below it."
          options={EXPERIENCE_LEVELS}
          initial={profile.experience}
          body={(value) => ({ value })}
        />
      );
    case 5:
      return <Location {...props} />;
    case 6:
      return <Employer {...props} />;
    case 7:
      return <Pay {...props} />;
    case 8:
      return (
        <Choice
          {...props}
          step={8}
          question="How should your agent work?"
          lead={
            editing
              ? "You can change this at any time."
              : "Three left. You can change this at any time."
          }
          options={AGENT_MODES}
          initial={profile.agent_mode}
          body={(value) => ({ value })}
        />
      );
    case 9:
      return (
        <Choice
          {...props}
          step={9}
          question="How many applications a week?"
          lead={
            editing
              ? "This only suggests a plan; nothing is charged."
              : "Two left. This only suggests a plan; nothing is charged."
          }
          options={WEEKLY_APPLICATIONS}
          initial={
            profile.weekly_applications === null
              ? null
              : String(profile.weekly_applications)
          }
          body={(value) => ({ value: Number(value) })}
        />
      );
    default:
      return <Cv {...props} />;
  }
}

function Choice({
  step,
  question,
  lead,
  options,
  initial,
  body,
  save,
  busy,
  editing,
}: StepProps & {
  step: number;
  question: string;
  lead: string;
  options: QuestionOption<string>[];
  initial: string | null;
  body: (value: string) => Record<string, unknown>;
}) {
  const [value, setValue] = useState(initial);
  return (
    <QuestionCard
      step={step}
      question={question}
      lead={lead}
      options={options}
      value={value}
      onChange={setValue}
      onContinue={() => value !== null && save(body(value))}
      busy={busy}
      editing={editing}
      pageTitle
      focusOnShow
    />
  );
}

const MAX_ROLES = 5;

function Roles({ profile, save, busy, editing }: StepProps) {
  const [options, setOptions] = useState<RoleOption[]>([]);
  const [chosen, setChosen] = useState(profile.roles);
  const [waitlisting, setWaitlisting] = useState(false);
  const [note, setNote] = useState(profile.waitlist ?? "");
  const [joined, setJoined] = useState(false);

  useEffect(() => {
    let current = true;
    reference
      .roles()
      .then((body) => current && setOptions(body.roles))
      .catch(() => undefined);
    return () => {
      current = false;
    };
  }, []);

  const label = (id: string) =>
    options.find((option) => option.id === id)?.label ?? id;
  const open = options.filter((option) => !chosen.includes(option.id));

  return (
    <QuestionCard<string>
      step={3}
      question="Which roles?"
      lead="Choose up to five. We match postings to these."
      options={[]}
      value={null}
      onChange={() => undefined}
      canContinue={chosen.length > 0}
      onContinue={() => save({ roles: chosen })}
      busy={busy}
      editing={editing}
      pageTitle
      focusOnShow
    >
      {chosen.length < MAX_ROLES ? (
        <SearchablePicker
          key={chosen.length}
          label="Add a role"
          placeholder="Search roles"
          options={open.map((option) => option.label)}
          value={null}
          onChange={(picked) => {
            const option = open.find((role) => role.label === picked);
            if (option) setChosen([...chosen, option.id]);
          }}
          noMatch={{
            message: "The beta supports Tech, Finance and Accounting.",
            label: "Join the waitlist",
            onClick: () => setWaitlisting(true),
          }}
        />
      ) : (
        <p className="onboarding-note">
          That's five, the most we match at once.
        </p>
      )}
      {chosen.length > 0 && (
        <ul className="onboarding-chips" aria-label="Chosen roles">
          {chosen.map((id) => (
            <li key={id} className="onboarding-chip">
              {label(id)}
              <button
                type="button"
                aria-label={`Remove ${label(id)}`}
                onClick={() =>
                  setChosen(chosen.filter((other) => other !== id))
                }
              >
                <X aria-hidden="true" />
              </button>
            </li>
          ))}
        </ul>
      )}
      {waitlisting &&
        (joined ? (
          <p className="onboarding-note" role="status">
            Thanks. We'll email you when we support it.
          </p>
        ) : (
          <div className="onboarding-stack">
            <TextField
              label="What role are you looking for?"
              value={note}
              onChange={setNote}
            />
            <Button
              variant="secondary"
              disabled={busy || note.trim() === ""}
              onClick={async () => {
                if (await save({ roles: [], waitlist: note })) setJoined(true);
              }}
            >
              Add me to the waitlist
            </Button>
          </div>
        ))}
    </QuestionCard>
  );
}

function Location({ profile, save, busy, editing }: StepProps) {
  const [cities, setCities] = useState<CityOption[]>([]);
  const [mode, setMode] = useState(profile.location_mode);
  const [city, setCity] = useState(profile.city);

  useEffect(() => {
    let current = true;
    reference
      .cities()
      .then((body) => current && setCities(body.cities))
      .catch(() => undefined);
    return () => {
      current = false;
    };
  }, []);

  const needsCity = mode === "city" || mode === "both";
  const cityLabel = cities.find((option) => option.id === city)?.label ?? null;
  return (
    <QuestionCard
      step={5}
      question="Where do you want to work?"
      lead="We look at roles in Canada only."
      options={[
        { value: "city", label: "In a city, on-site or hybrid" },
        { value: "remote", label: "Remote within Canada" },
        { value: "both", label: "Both" },
      ]}
      value={mode}
      onChange={setMode}
      canContinue={mode !== null && (!needsCity || city !== null)}
      onContinue={() => save(needsCity ? { mode, city } : { mode })}
      busy={busy}
      editing={editing}
      pageTitle
      focusOnShow
    >
      {needsCity && cities.length > 0 && (
        <SearchablePicker
          label="City"
          placeholder="Search Canadian cities"
          options={cities.map((option) => option.label)}
          value={cityLabel}
          onChange={(picked) =>
            setCity(
              cities.find((option) => option.label === picked)?.id ?? null,
            )
          }
          noMatch={{
            message: "We list Canadian cities only.",
            label: "Work remotely instead",
            onClick: () => setMode("remote"),
          }}
        />
      )}
    </QuestionCard>
  );
}

export const EMPLOYERS = {
  tech: [
    { value: "startup", label: "A start-up" },
    { value: "established_tech", label: "An established tech company" },
    {
      value: "enterprise_public",
      label: "A bank, a large company or the public sector",
    },
  ],
  finance: [
    {
      value: "bank_insurer_pension",
      label: "A bank, an insurer or a pension fund",
    },
    { value: "accounting_firm", label: "An accounting firm" },
    { value: "corporate_finance", label: "The finance team of a company" },
  ],
};

function Employer({ profile, save, busy, editing }: StepProps) {
  const [kind, setKind] = useState(profile.employer_kind);
  const [companies, setCompanies] = useState(profile.companies.join(", "));
  return (
    <QuestionCard
      step={6}
      question="Which kind of employer?"
      lead="Name up to five companies too, if you like, and we look there first."
      options={EMPLOYERS[profile.family ?? "tech"]}
      value={kind}
      onChange={setKind}
      onContinue={() =>
        kind !== null &&
        save({
          kind,
          companies: companies
            .split(",")
            .map((name) => name.trim())
            .filter((name) => name !== ""),
        })
      }
      busy={busy}
      editing={editing}
      pageTitle
      focusOnShow
    >
      <TextField
        label="Companies you'd like to work for (optional)"
        placeholder="Up to five, separated by commas"
        value={companies}
        onChange={setCompanies}
      />
    </QuestionCard>
  );
}

const money = new Intl.NumberFormat("en-CA", {
  style: "currency",
  currency: "CAD",
  maximumFractionDigits: 0,
});

function Pay({ profile, save, busy, editing }: StepProps) {
  const [bands, setBands] = useState<number[]>([]);
  const [fromPostings, setFromPostings] = useState(false);
  const [value, setValue] = useState(
    profile.pay_floor === null ? null : String(profile.pay_floor),
  );

  useEffect(() => {
    let current = true;
    profileApi
      .payBands()
      .then((body) => {
        if (!current) return;
        setBands(body.bands);
        setFromPostings(body.from_postings);
      })
      .catch(() => undefined);
    return () => {
      current = false;
    };
  }, []);

  return (
    <QuestionCard
      step={7}
      question="What base pay are you aiming for?"
      lead={
        bands.length === 0
          ? "Working out pay for roles like yours…"
          : fromPostings
            ? "From the pay posted for roles like yours."
            : "A starting guide for roles like yours. It sharpens as we read more postings."
      }
      options={bands.map((band) => ({
        value: String(band),
        label: `${money.format(band)} or more`,
      }))}
      value={value}
      onChange={setValue}
      onContinue={() => value !== null && save({ floor: Number(value) })}
      busy={busy}
      editing={editing}
      pageTitle
      focusOnShow
    />
  );
}

/** The kinds the server reads (objectives 19 and 20); it decides by the file's bytes. */
const ACCEPT = [
  ".pdf",
  ".docx",
  ".odt",
  ".rtf",
  ".txt",
  ".md",
  "application/pdf",
  "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
  "application/vnd.oasis.opendocument.text",
  "application/rtf",
  "text/plain",
  "text/markdown",
].join(",");

function Cv({ save, busy, sent, editing }: StepProps) {
  const input = useRef<HTMLInputElement>(null);
  const [pasting, setPasting] = useState(false);
  const [text, setText] = useState("");
  const [sending, setSending] = useState(false);
  const [problem, setProblem] = useState<string>();

  async function send(action: () => Promise<unknown>) {
    setSending(true);
    setProblem(undefined);
    try {
      await action();
      await sent();
    } catch (error) {
      setProblem(error instanceof ApiError ? error.message : UNREACHABLE);
      setSending(false);
    }
  }

  // One primary action at a time (Apple's guidelines on buttons): uploading a file, or,
  // once the person chose to paste, using the pasted text. The other ways on are plain.
  return (
    <QuestionCard<string>
      step={10}
      question={editing ? "Add a new CV" : "Add your CV"}
      lead={
        editing
          ? "It takes the place of the one you gave: your matches and their reasons are worked out again from it. Leave out anything you wouldn't share with an employer."
          : "It becomes the evidence behind every application. Leave out anything you wouldn't share with an employer."
      }
      options={[]}
      value={null}
      onChange={() => undefined}
      canContinue={!pasting || text.trim() !== ""}
      continueLabel={pasting ? "Use this text" : "Upload your CV"}
      onContinue={() =>
        pasting ? void send(() => cvApi.paste(text)) : input.current?.click()
      }
      busy={busy || sending}
      editing={editing}
      pageTitle
      focusOnShow
      after={
        <>
          {!pasting && (
            <p className="onboarding-caption">
              PDF, Word, OpenDocument, RTF or text, up to 10 MB.
            </p>
          )}
          <div className="onboarding-alternatives">
            <Button
              variant="plain"
              disabled={sending}
              onClick={() => setPasting(!pasting)}
            >
              {pasting ? "Upload a file instead" : "Paste the text instead"}
            </Button>
            {/* Changing a CV later, there is nothing to put off: the way back is above. */}
            {!editing && (
              <Button
                variant="plain"
                disabled={busy || sending}
                onClick={() => save({ value: "later" })}
              >
                Add it later
              </Button>
            )}
          </div>
        </>
      }
    >
      <input
        ref={input}
        type="file"
        accept={ACCEPT}
        hidden
        aria-label="CV file"
        onChange={(event) => {
          const file = event.target.files?.[0];
          event.target.value = "";
          if (file) void send(() => cvApi.upload(file));
        }}
      />
      {pasting && (
        <div className="field">
          <label className="field-label" htmlFor="cv-text">
            Your CV as text
          </label>
          <textarea
            id="cv-text"
            className="field-input onboarding-textarea"
            value={text}
            onChange={(event) => setText(event.target.value)}
          />
        </div>
      )}
      {problem && (
        <p className="onboarding-problem" role="alert">
          {problem}
        </p>
      )}
    </QuestionCard>
  );
}

const STAGES = [
  { status: "received", label: "Received" },
  { status: "reading", label: "Opening the file" },
  { status: "understanding", label: "Reading your experience" },
  { status: "done", label: "Done" },
] as const;

/** Live stages while the CV is read, never a bare spinner (spec 3.3). */
export function Reading({
  onSettled,
}: {
  onSettled: (state: CvState) => void;
}) {
  const [state, setState] = useState<CvState>();
  const settle = useRef(onSettled);
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => heading.current?.focus(), []);
  useEffect(() => {
    settle.current = onSettled;
  });

  useEffect(() => {
    let current = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const poll = async () => {
      try {
        const next = await cvApi.get();
        if (!current) return;
        setState(next);
        const status = next.document?.status;
        if (status === "done" || status === "queued" || status === "failed") {
          settle.current(next);
          return;
        }
      } catch {
        // Try again at the next tick.
      }
      if (current) timer = setTimeout(poll, 800);
    };
    void poll();
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, []);

  const at = STAGES.findIndex(
    (stage) => stage.status === (state?.document?.status ?? "received"),
  );
  return (
    <section className="question" aria-labelledby="reading-heading">
      <title>Reading your CV</title>
      <h1
        className="question-heading"
        id="reading-heading"
        tabIndex={-1}
        ref={heading}
      >
        <span className="question-text">Reading your CV</span>
      </h1>
      <CvStages at={at} />
    </section>
  );
}

/** The stages of reading a CV, with the one in progress marked. The site shows them too. */
export function CvStages({ at }: { at: number }) {
  return (
    <ol className="onboarding-stages" aria-live="polite">
      {STAGES.map((stage, n) => (
        <li
          key={stage.status}
          className="onboarding-stage"
          data-state={n < at ? "done" : n === at ? "now" : "later"}
          aria-current={n === at ? "step" : undefined}
        >
          {n < at ? (
            <Check aria-hidden="true" />
          ) : (
            <span className="onboarding-dot" aria-hidden="true" />
          )}
          {stage.label}
        </li>
      ))}
    </ol>
  );
}

function Done({
  read,
  onContinue,
}: {
  read?: CvState;
  onContinue: () => void;
}) {
  const strength = read?.strength;
  const problem = read?.document?.problem;
  const [first, setFirst] = useState<Match[]>();

  useEffect(() => {
    let current = true;
    matchesApi
      .refresh()
      .then((found) => current && setFirst(found.matches.slice(0, 3)))
      .catch(() => current && setFirst([]));
    return () => {
      current = false;
    };
  }, []);
  return (
    <div className="onboarding-done">
      <QuestionCard<string>
        step={TOTAL}
        question="You're all set"
        lead="Here is what your agent found first. It keeps looking every day."
        options={[]}
        value={null}
        onChange={() => undefined}
        canContinue
        complete
        onContinue={onContinue}
        pageTitle
        focusOnShow
      >
        {first === undefined ? (
          <p className="onboarding-note" aria-busy="true">
            Finding your first matches…
          </p>
        ) : first.length > 0 ? (
          <MatchList matches={first} label="Your first matches" />
        ) : (
          <p className="onboarding-note">
            No open roles fit yet. New postings arrive every few hours: look
            again tomorrow.
          </p>
        )}
        {/* After the matches (the reward comes first): how complete the profile is. */}
        {strength && (
          <div className="onboarding-strength">
            <p>Your profile is {strength.percent}% complete.</p>
            <ul className="onboarding-tips" aria-label="Ways to raise it">
              {strength.tips.map((tip) => (
                <li key={tip}>{tip}</li>
              ))}
            </ul>
          </div>
        )}
        {!strength && problem && <p className="onboarding-note">{problem}</p>}
      </QuestionCard>
      <Confetti />
    </div>
  );
}

// Paper in the page's own black, white and greys.
const COLOURS = [
  "var(--color-tint)",
  "var(--color-secondary-text)",
  "var(--color-tertiary-label)",
];

/** A short burst over the completion card; nothing at all with reduced motion (spec 3.3). */
export function Confetti() {
  const reduced = useReducedMotion();
  if (reduced) return null;
  return (
    <div className="confetti" aria-hidden="true">
      {Array.from({ length: 24 }, (_, n) => (
        <motion.span
          key={n}
          className="confetti-piece"
          style={{
            left: `${(n * 37) % 100}%`,
            background: COLOURS[n % COLOURS.length],
          }}
          initial={{ y: -16, rotate: 0, opacity: 1 }}
          animate={{ y: 320, rotate: (n % 2 ? 1 : -1) * 270, opacity: 0 }}
          transition={{ duration: 1.6 + (n % 5) * 0.15, ease: "easeOut" }}
        />
      ))}
    </div>
  );
}
