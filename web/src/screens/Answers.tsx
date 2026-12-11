import { ChevronLeft } from "lucide-react";
import { useState } from "react";
import {
  ApiError,
  UNREACHABLE,
  profile as profileApi,
  type CvState,
  type Profile,
  type ProfileState,
} from "../api";
import { ButtonLink } from "../components/Button";
import { useToast } from "../components/Toast";
import { navigate } from "../router";
import {
  AGENT_MODES,
  EMPLOYERS,
  EXPERIENCE_LEVELS,
  QuestionStep,
  Reading,
  SEARCH_STAGES,
  WEEKLY_APPLICATIONS,
  WORK_STATUSES,
  type Save,
} from "./Onboarding";
import "./Onboarding.css";

const money = new Intl.NumberFormat("en-CA", {
  style: "currency",
  currency: "CAD",
  maximumFractionDigits: 0,
});

const NOT_ANSWERED = "Not answered";

const named = (
  options: { value: string; label: string }[],
  value: string | null,
) => options.find((option) => option.value === value)?.label ?? NOT_ANSWERED;

const PLACES: Record<string, string> = {
  city: "A city, on-site or hybrid",
  remote: "Remote within Canada",
  both: "A city, or remote",
};

/** The CV is question 10: changed from the settings like the others, on a row of its own. */
export const CV_STEP = 10;

/**
 * The answers a person can change after the questions: what the settings call each one,
 * and the answer in a few words. (The CV has a row of its own: `CV_STEP`.)
 */
export const ANSWERS: {
  step: number;
  title: string;
  value: (profile: Profile) => string;
}[] = [
  {
    step: 1,
    title: "Your search",
    value: (profile) => named(SEARCH_STAGES, profile.search_stage),
  },
  {
    step: 2,
    title: "Work status",
    value: (profile) => named(WORK_STATUSES, profile.work_status),
  },
  {
    step: 3,
    title: "Roles",
    value: (profile) =>
      profile.roles.length === 1 ? "1 role" : `${profile.roles.length} roles`,
  },
  {
    step: 4,
    title: "Experience",
    value: (profile) => named(EXPERIENCE_LEVELS, profile.experience),
  },
  {
    step: 5,
    title: "Where",
    value: (profile) => PLACES[profile.location_mode ?? ""] ?? NOT_ANSWERED,
  },
  {
    step: 6,
    title: "Employers",
    value: (profile) =>
      named(EMPLOYERS[profile.family ?? "tech"], profile.employer_kind),
  },
  {
    step: 7,
    title: "Pay",
    value: (profile) =>
      profile.pay_floor === null
        ? NOT_ANSWERED
        : `${money.format(profile.pay_floor)} or more`,
  },
  {
    step: 8,
    title: "Your agent",
    value: (profile) => named(AGENT_MODES, profile.agent_mode),
  },
  {
    step: 9,
    title: "Applications a week",
    value: (profile) =>
      named(
        WEEKLY_APPLICATIONS,
        profile.weekly_applications === null
          ? null
          : String(profile.weekly_applications),
      ),
  },
];

const EMPLOYER_STEP = 6;

/**
 * One of the questions again, to change its answer: the same card as in the flow, without
 * its progress, and a way back that changes nothing. Saving goes back to the settings; the
 * matches follow on the next visit (the profile has a new version, so they are worked out
 * again).
 */
export function EditAnswer({
  step,
  state,
  onSaved,
}: {
  step: number;
  state: ProfileState;
  onSaved: (next: ProfileState) => void;
}) {
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string>();
  // A new CV was accepted and is being read.
  const [reading, setReading] = useState(false);
  const toast = useToast();

  /** The new CV has been read, is waiting to be, or could not be. */
  function settled({ document }: CvState) {
    if (document?.status === "failed") {
      setProblem(document.problem ?? "This CV could not be read.");
      setReading(false);
      return;
    }
    toast({
      message:
        document?.status === "done"
          ? "Your new CV has been read. Your matches follow on your next visit."
          : "Your new CV is waiting to be read. Your matches follow once it has been.",
    });
    navigate("/settings", { replace: true });
  }

  const save: Save = async (body) => {
    setBusy(true);
    setProblem(undefined);
    try {
      const next = await profileApi.answer(step, body);
      onSaved(next);
      if (next.profile.employer_kind === null && step !== EMPLOYER_STEP) {
        // Roles of another kind have other kinds of employer: that answer was cleared, and
        // the questions after it cannot be changed until it is given again.
        toast({
          message: "Saved. Now the kind of employer: it goes with the roles.",
        });
        navigate(`/settings/answers/${EMPLOYER_STEP}`, { replace: true });
      } else {
        toast({ message: "Saved. Your matches follow on your next visit." });
        navigate("/settings", { replace: true });
      }
      return true;
    } catch (error) {
      setProblem(error instanceof ApiError ? error.message : UNREACHABLE);
      return false;
    } finally {
      setBusy(false);
    }
  };

  return (
    <main className="onboarding">
      <div className="onboarding-column">
        <div className="onboarding-bar">
          <ButtonLink variant="plain" to="/settings">
            <ChevronLeft aria-hidden="true" />
            Settings
          </ButtonLink>
        </div>
        {reading ? (
          <Reading onSettled={settled} />
        ) : (
          <QuestionStep
            key={step}
            step={step}
            profile={state.profile}
            save={save}
            busy={busy}
            sent={async () => {
              setProblem(undefined);
              setReading(true);
            }}
            editing
          />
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
