import { lazy, Suspense, useCallback, useEffect, useState } from "react";
import {
  ApiError,
  UNREACHABLE,
  account,
  profile as profileApi,
  type ProfileState,
  type User,
} from "./api";
import { Button } from "./components/Button";
import { navigate, usePath } from "./router";
import { Auth } from "./screens/Auth";
import { Home } from "./screens/Home";
import { Onboarding } from "./screens/Onboarding";
import { keepReturn, takeReturn } from "./returnTo";

// The component gallery is for building and design review, not for users: loaded only on /gallery.
const Gallery = lazy(() =>
  import("./Gallery").then((module) => ({ default: module.Gallery })),
);
// The first page is for people who are not signed in: loaded only for them.
const Landing = lazy(() =>
  import("./site/Landing").then((module) => ({ default: module.Landing })),
);
// Changing an answer comes from the settings: loaded with them.
const EditAnswer = lazy(() =>
  import("./screens/Answers").then((module) => ({
    default: module.EditAnswer,
  })),
);
// Each of these is opened by some people and not by others: loaded when first opened.
const Cv = lazy(() =>
  import("./screens/Cv").then((module) => ({ default: module.Cv })),
);
const Applications = lazy(() =>
  import("./screens/Applications").then((module) => ({
    default: module.Applications,
  })),
);
const Prepared = lazy(() =>
  import("./screens/Prepared").then((module) => ({
    default: module.Prepared,
  })),
);
const Employer = lazy(() =>
  import("./screens/Employer").then((module) => ({ default: module.Employer })),
);
const PostingEditor = lazy(() =>
  import("./screens/PostingEditor").then((module) => ({
    default: module.PostingEditor,
  })),
);
const JobPage = lazy(() =>
  import("./screens/JobPage").then((module) => ({ default: module.JobPage })),
);
const JoinCompany = lazy(() =>
  import("./screens/JoinCompany").then((module) => ({
    default: module.JoinCompany,
  })),
);
// Opened from the foot of an email, signed in or out: loaded only then.
const StopEmails = lazy(() =>
  import("./screens/StopEmails").then((module) => ({
    default: module.StopEmails,
  })),
);
// Settings are opened rarely, and bring the sheet with them: loaded when first opened.
const Settings = lazy(() =>
  import("./screens/Settings").then((module) => ({ default: module.Settings })),
);

/** Who is signed in: unknown until `GET /api/v1/me` answers, then a user or nobody. */
type Session = { state: "checking" } | { state: "known"; user?: User };

export function App() {
  const path = usePath();
  const [session, setSession] = useState<Session>({ state: "checking" });
  // Signing out, or a session that has ended, leads to sign-in, not to the first page.
  const signedOut = useCallback(() => {
    setSession({ state: "known" });
    navigate("/sign-in", { replace: true });
  }, []);

  useEffect(() => {
    let current = true;
    account
      .me()
      .then((user) => current && setSession({ state: "known", user }))
      // 401 means nobody; any other failure also shows the sign-in screen, which says
      // what went wrong when the person tries.
      .catch(() => current && setSession({ state: "known" }));
    return () => {
      current = false;
    };
  }, []);

  const authScreen = path === "/sign-in" || path === "/sign-up";
  // The stop link of an email works the same signed in or out.
  const stop = /^\/stop\/([\w-]+)$/.exec(path);
  const user = session.state === "known" ? session.user : undefined;
  // Signed in, the sign-in screens lead home. Signed out, "/" is the first page and every
  // other path of the app leads to sign-in.
  const target =
    path === "/gallery" || stop || session.state === "checking"
      ? undefined
      : user && authScreen
        ? "/"
        : !user && !authScreen && path !== "/"
          ? "/sign-in"
          : undefined;

  useEffect(() => {
    if (!target) return;
    // An invitation opened signed out is opened again once the person has signed in.
    if (target === "/sign-in") keepReturn(path);
    navigate(target, { replace: true });
  }, [target, path]);

  if (path === "/gallery") {
    return (
      <Suspense fallback={<main aria-busy="true" />}>
        <Gallery />
      </Suspense>
    );
  }
  if (stop) {
    return (
      <Suspense fallback={<main aria-busy="true" />}>
        <StopEmails token={stop[1] as string} />
      </Suspense>
    );
  }
  if (session.state === "checking" || target) {
    return <main aria-busy="true" />;
  }
  if (user) {
    return <SignedIn key={user.id} user={user} onSignedOut={signedOut} />;
  }
  if (path === "/") {
    return (
      <Suspense fallback={<main aria-busy="true" />}>
        <Landing />
      </Suspense>
    );
  }
  return (
    <Auth
      key={path}
      mode={path === "/sign-up" ? "sign-up" : "sign-in"}
      onSignedIn={(signedIn) => setSession({ state: "known", user: signedIn })}
    />
  );
}

/**
 * A signed-in user: the questions until the profile is complete, then the matches, with the
 * settings on `/settings`.
 */
function SignedIn({
  user,
  onSignedOut,
}: {
  user: User;
  onSignedOut: () => void;
}) {
  const path = usePath();
  const [state, setState] = useState<ProfileState>();
  const [problem, setProblem] = useState<string>();
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    let current = true;
    profileApi
      .get()
      .then((loaded) => current && setState(loaded))
      .catch((error: unknown) => {
        if (!current) return;
        if (error instanceof ApiError && error.status === 401) onSignedOut();
        else
          setProblem(error instanceof ApiError ? error.message : UNREACHABLE);
      });
    return () => {
      current = false;
    };
  }, [attempt, onSignedOut]);

  // Signed in with the questions answered: an invitation kept from before sign-in opens now.
  const ready = state?.profile.complete === true;
  useEffect(() => {
    if (!ready) return;
    const back = takeReturn();
    if (back) navigate(back, { replace: true });
  }, [ready]);

  if (problem) {
    return (
      <main className="auth">
        <div className="auth-form">
          <p className="auth-problem" role="alert">
            {problem}
          </p>
          <Button
            variant="primary"
            onClick={() => {
              setProblem(undefined);
              setAttempt(attempt + 1);
            }}
          >
            Try again
          </Button>
        </div>
      </main>
    );
  }
  if (!state) return <main aria-busy="true" />;
  if (!state.profile.complete) {
    return <Onboarding initial={state} onDone={setState} />;
  }
  // One of the ten questions again, to change its answer (the tenth is the CV).
  const answer = /^\/settings\/answers\/([1-9]|10)$/.exec(path);
  if (answer) {
    return (
      <Suspense fallback={<main aria-busy="true" />}>
        <EditAnswer
          key={path}
          step={Number(answer[1])}
          state={state}
          onSaved={setState}
        />
      </Suspense>
    );
  }
  if (path === "/settings") {
    return (
      <Suspense fallback={<main aria-busy="true" />}>
        <Settings
          user={user}
          profile={state.profile}
          emails={state.profile.reminders}
          onEmails={(reminders) =>
            setState({ ...state, profile: { ...state.profile, reminders } })
          }
          onSignedOut={onSignedOut}
        />
      </Suspense>
    );
  }
  const features = user.features ?? [];
  if (path === "/cv") {
    return (
      <Suspense fallback={<main aria-busy="true" />}>
        <Cv features={features} />
      </Suspense>
    );
  }
  // The hiring side: the person's companies, a new role for one, or a role being edited.
  const editing = /^\/employer\/(new|postings)\/([\w-]+)$/.exec(path);
  const job = /^\/jobs\/([\w-]+)$/.exec(path);
  const joining = /^\/employer\/join\/([\w-]+)$/.exec(path);
  if (path === "/employer" || editing || job || joining) {
    return (
      <Suspense fallback={<main aria-busy="true" />}>
        {joining ? (
          <JoinCompany
            key={path}
            token={joining[1] as string}
            features={features}
          />
        ) : job ? (
          <JobPage key={path} id={job[1] as string} features={features} />
        ) : editing ? (
          <PostingEditor
            key={path}
            features={features}
            {...(editing[1] === "new"
              ? { company: editing[2] }
              : { id: editing[2] })}
          />
        ) : (
          <Employer features={features} />
        )}
      </Suspense>
    );
  }
  // A CV written for one match (behind the feature `tailoring`).
  const prepared = /^\/matches\/([\w-]+)\/cv$/.exec(path);
  if (prepared && features.includes("tailoring")) {
    return (
      <Suspense fallback={<main aria-busy="true" />}>
        <Prepared key={path} job={prepared[1] as string} features={features} />
      </Suspense>
    );
  }
  if (path === "/applications" && features.includes("applications")) {
    return (
      <Suspense fallback={<main aria-busy="true" />}>
        <Applications features={features} />
      </Suspense>
    );
  }
  return <Home features={features} />;
}
