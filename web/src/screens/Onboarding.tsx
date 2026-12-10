import { X } from "lucide-react";
import { motion, useReducedMotion } from "motion/react";
import { useEffect, useState } from "react";
import {
  ApiError,
  UNREACHABLE,
  profile as profileApi,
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
import "./Onboarding.css";

/** Saves one answer; resolves to whether it was stored. */
type Save = (body: Record<string, unknown>) => Promise<boolean>;

type StepProps = { profile: Profile; save: Save; busy: boolean };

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
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string>();

  const save: Save = async (body) => {
    setBusy(true);
    setProblem(undefined);
    try {
      const next = await profileApi.answer(step, body);
      setState(next);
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

  const props = { profile: state.profile, save, busy };
  return (
    <main className="onboarding">
      <div className="onboarding-column">
        {done ? (
          <Done onContinue={() => onDone(state)} />
        ) : (
          <>
            {step > 1 && (
              <div className="onboarding-back">
                <Button
                  variant="plain"
                  disabled={busy}
                  onClick={() => {
                    setProblem(undefined);
                    setStep(step - 1);
                  }}
                >
                  Back
                </Button>
              </div>
            )}
            <Step key={step} step={step} {...props} />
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

function Step({ step, ...props }: StepProps & { step: number }) {
  const { profile } = props;
  switch (step) {
    case 1:
      return (
        <Choice
          {...props}
          step={1}
          question="Where are you in your search?"
          lead="Ten quick questions, about two minutes. This sets how often we look."
          options={[
            { value: "now", label: "Applying now" },
            { value: "selective", label: "Open but selective" },
            { value: "later", label: "Planning ahead" },
          ]}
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
          options={[
            { value: "citizen_pr", label: "Citizen or permanent resident" },
            { value: "work_permit", label: "Work permit" },
            { value: "needs_sponsorship", label: "Would need sponsorship" },
          ]}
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
          options={[
            { value: "early", label: "Student or under 2 years" },
            { value: "mid", label: "2 to 7 years" },
            { value: "senior", label: "8 or more, or leading people" },
          ]}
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
          lead="Three left. You can change this at any time."
          options={[
            { value: "copilot", label: "Prepare each one and I approve" },
            { value: "autopilot", label: "Apply for me within my rules" },
            { value: "later", label: "Decide later" },
          ]}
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
          lead="Two left. This only suggests a plan; nothing is charged."
          options={[
            { value: "5", label: "Up to 5" },
            { value: "15", label: "Up to 15" },
            { value: "25", label: "Up to 25" },
          ]}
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
      pageTitle
    />
  );
}

const MAX_ROLES = 5;

function Roles({ profile, save, busy }: StepProps) {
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
      pageTitle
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

function Location({ profile, save, busy }: StepProps) {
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
      pageTitle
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

const EMPLOYERS = {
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

function Employer({ profile, save, busy }: StepProps) {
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
      pageTitle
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

function Pay({ profile, save, busy }: StepProps) {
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
      pageTitle
    />
  );
}

function Cv({ save, busy }: StepProps) {
  return (
    <QuestionCard<string>
      step={10}
      question="Add your CV"
      lead="Your CV is the evidence behind every application. You can add it later."
      options={[]}
      value={null}
      onChange={() => undefined}
      canContinue
      continueLabel="Add it later"
      onContinue={() => save({ value: "later" })}
      busy={busy}
      pageTitle
    />
  );
}

function Done({ onContinue }: { onContinue: () => void }) {
  return (
    <div className="onboarding-done">
      <QuestionCard<string>
        step={TOTAL}
        question="You're all set"
        lead="We're finding your first matches. They appear here as soon as they're ready."
        options={[]}
        value={null}
        onChange={() => undefined}
        canContinue
        complete
        onContinue={onContinue}
        pageTitle
      />
      <Confetti />
    </div>
  );
}

const COLOURS = [
  "var(--color-tint)",
  "var(--color-success)",
  "var(--color-warning)",
  "var(--color-destructive)",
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
