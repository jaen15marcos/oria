import { useState, type FormEvent } from "react";
import { ApiError, account, type User } from "../api";
import { Button } from "../components/Button";
import { TextField } from "../components/TextField";
import { Link } from "../router";
import { BRAND } from "../brand";
import { HEARD_FROM, channel, type HeardFrom } from "../channel";
import "./Auth.css";

export type AuthMode = "sign-in" | "sign-up";

// The server holds the same limits (crates/auth); checking here only saves a round trip.
const PASSWORD_MIN = 10;

export function checkEmail(value: string): string | undefined {
  const trimmed = value.trim();
  if (trimmed === "") return "Enter your email address.";
  if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(trimmed))
    return "Enter an email address like name@example.ca.";
  return undefined;
}

export function checkNewPassword(value: string): string | undefined {
  if ([...value].length < PASSWORD_MIN)
    return `Use at least ${PASSWORD_MIN} characters.`;
  return undefined;
}

const copy = {
  "sign-in": {
    title: "Sign in",
    lead: "Welcome back. Your matches are waiting.",
    action: "Sign in",
    busy: "Signing in…",
    switchText: "New here?",
    switchLink: "Create an account",
    switchTo: "/sign-up",
  },
  "sign-up": {
    title: "Create your account",
    lead: "Ten questions, then jobs that fit you, every morning.",
    action: "Create account",
    busy: "Creating account…",
    switchText: "Already have an account?",
    switchLink: "Sign in",
    switchTo: "/sign-in",
  },
} as const;

/** Sign-in and sign-up: one screen, two modes, the same two fields. */
export function Auth({
  mode,
  onSignedIn,
}: {
  mode: AuthMode;
  onSignedIn: (user: User) => void;
}) {
  const text = copy[mode];
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [oldEnough, setOldEnough] = useState(false);
  const [heardFrom, setHeardFrom] = useState<HeardFrom | "">("");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<{
    field?: "email" | "password" | "age";
    message: string;
  }>();

  async function submit(event: FormEvent) {
    event.preventDefault();
    const local =
      (checkEmail(email) && {
        field: "email" as const,
        message: checkEmail(email) as string,
      }) ||
      (mode === "sign-up" &&
        checkNewPassword(password) && {
          field: "password" as const,
          message: checkNewPassword(password) as string,
        }) ||
      (password === "" && {
        field: "password" as const,
        message: "Enter your password.",
      }) ||
      (mode === "sign-up" &&
        !oldEnough && {
          field: "age" as const,
          message: "Confirm that you are 16 or older to create an account.",
        }) ||
      undefined;
    setProblem(local);
    if (local) return;
    setBusy(true);
    try {
      const user =
        mode === "sign-in"
          ? await account.signIn(email, password)
          : await account.signUp(
              email,
              password,
              oldEnough,
              channel(),
              heardFrom || null,
            );
      onSignedIn(user);
    } catch (error) {
      const failure =
        error instanceof ApiError
          ? error
          : new ApiError(0, "unexpected", String(error));
      const field =
        failure.code === "invalid_email" || failure.code === "email_taken"
          ? "email"
          : failure.code === "weak_password"
            ? "password"
            : failure.code === "confirm_age"
              ? "age"
              : undefined;
      setProblem({ field, message: failure.message });
      setBusy(false);
    }
  }

  return (
    <main className="auth">
      <div className="auth-bar">
        <Link className="auth-brand" to="/" aria-label={`${BRAND}, first page`}>
          {BRAND}
        </Link>
      </div>
      <form className="auth-form" onSubmit={submit} noValidate>
        <header className="auth-header">
          <h1 className="auth-title">{text.title}</h1>
          <p className="auth-lead">{text.lead}</p>
        </header>
        <div className="auth-fields">
          <TextField
            label="Email"
            type="email"
            name="email"
            inputMode="email"
            autoComplete="email"
            required
            value={email}
            onChange={setEmail}
            validate={checkEmail}
            error={problem?.field === "email" ? problem.message : undefined}
          />
          <TextField
            label="Password"
            type="password"
            name="password"
            autoComplete={
              mode === "sign-in" ? "current-password" : "new-password"
            }
            required
            value={password}
            onChange={setPassword}
            validate={mode === "sign-up" ? checkNewPassword : undefined}
            error={problem?.field === "password" ? problem.message : undefined}
          />
        </div>
        {mode === "sign-up" && (
          <div className="auth-check">
            <label>
              <input
                type="checkbox"
                name="age"
                checked={oldEnough}
                aria-invalid={problem?.field === "age"}
                aria-describedby={
                  problem?.field === "age" ? "age-message" : undefined
                }
                onChange={(event) => setOldEnough(event.target.checked)}
              />
              I am 16 or older
            </label>
            {problem?.field === "age" && (
              <p className="auth-problem" id="age-message">
                {problem.message}
              </p>
            )}
          </div>
        )}
        {mode === "sign-up" && (
          <div className="field">
            <label className="field-label" htmlFor="heard-from">
              Where did you hear about {BRAND}? (optional)
            </label>
            <select
              id="heard-from"
              name="heard-from"
              className="auth-select"
              value={heardFrom}
              onChange={(event) =>
                setHeardFrom(event.target.value as HeardFrom | "")
              }
            >
              <option value="">Choose one, or leave it</option>
              {(Object.entries(HEARD_FROM) as [HeardFrom, string][]).map(
                ([key, words]) => (
                  <option key={key} value={key}>
                    {words}
                  </option>
                ),
              )}
            </select>
          </div>
        )}
        {problem && problem.field === undefined && (
          <p className="auth-problem" role="alert">
            {problem.message}
          </p>
        )}
        <Button variant="primary" type="submit" disabled={busy}>
          {busy ? text.busy : text.action}
        </Button>
        <p className="auth-switch">
          {text.switchText} <Link to={text.switchTo}>{text.switchLink}</Link>
        </p>
      </form>
    </main>
  );
}
