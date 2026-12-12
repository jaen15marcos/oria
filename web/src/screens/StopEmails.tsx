import { useEffect, useState } from "react";
import { ApiError, UNREACHABLE, emails } from "../api";
import { BRAND } from "../brand";
import { Button } from "../components/Button";
import { Link } from "../router";
import "./Auth.css";

/**
 * `/stop/{token}`: the link at the foot of every email (spec 12). It works without signing
 * in. Opening it changes nothing, so a mail program that follows links stops nothing; the
 * button does.
 */
export function StopEmails({ token }: { token: string }) {
  const [on, setOn] = useState<boolean>();
  const [gone, setGone] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string>();

  useEffect(() => {
    let current = true;
    emails
      .stopState(token)
      .then((state) => current && setOn(state.on))
      .catch((error: unknown) => {
        if (!current) return;
        if (error instanceof ApiError && error.status === 404) setGone(true);
        else
          setProblem(error instanceof ApiError ? error.message : UNREACHABLE);
      });
    return () => {
      current = false;
    };
  }, [token]);

  async function stop() {
    setBusy(true);
    setProblem(undefined);
    try {
      setOn((await emails.stop(token)).on);
    } catch (error: unknown) {
      setProblem(error instanceof ApiError ? error.message : UNREACHABLE);
    } finally {
      setBusy(false);
    }
  }

  const title = gone
    ? "This link does not work"
    : on === false
      ? "No more emails"
      : "Stop emails from oria?";
  const lead = gone
    ? "It may have been copied only in part. The link at the foot of any of our emails stops them, and so does the email switch in your settings."
    : on === false
      ? "We will not email you again. To have them back, turn on emails in your settings."
      : "Reminders and summaries of the roles your agent finds stop at once. Your account and your matches stay as they are.";
  return (
    <main className="auth">
      <div className="auth-bar">
        <Link className="auth-brand" to="/" aria-label={`${BRAND}, first page`}>
          {BRAND}
        </Link>
      </div>
      <div className="auth-form">
        <header className="auth-header">
          <h1 className="auth-title">{title}</h1>
          {(on !== undefined || gone) && <p className="auth-lead">{lead}</p>}
        </header>
        {problem && (
          <p className="auth-problem" role="alert">
            {problem}
          </p>
        )}
        {on === true && (
          <Button variant="primary" disabled={busy} onClick={() => void stop()}>
            {busy ? "Stopping…" : "Stop the emails"}
          </Button>
        )}
        {(on === false || gone) && (
          <Link className="button button-secondary" to="/settings">
            Open your settings
          </Link>
        )}
      </div>
    </main>
  );
}
