import { useState } from "react";
import { ApiError, account, type User } from "../api";
import { Button } from "../components/Button";
import "./Auth.css";

/** Where a signed-in user with a complete profile lands until the matches (M1-08) arrive. */
export function Home({
  user,
  onSignedOut,
}: {
  user: User;
  onSignedOut: () => void;
}) {
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [problem, setProblem] = useState<string>();

  async function run(action: () => Promise<unknown>, fallback: string) {
    setBusy(true);
    setProblem(undefined);
    try {
      await action();
      onSignedOut();
    } catch (error) {
      setProblem(error instanceof ApiError ? error.message : fallback);
      setBusy(false);
    }
  }

  return (
    <main className="auth">
      <div className="auth-form">
        <header className="auth-header">
          <h1 className="auth-title">You're in</h1>
          <p className="auth-lead">Signed in as {user.email}.</p>
        </header>
        {problem && (
          <p className="auth-problem" role="alert">
            {problem}
          </p>
        )}
        <Button
          variant="secondary"
          onClick={() => run(account.signOut, "Could not sign out.")}
          disabled={busy}
        >
          Sign out
        </Button>
        {confirming ? (
          <div className="auth-header" role="group" aria-label="Delete account">
            <p className="auth-lead">
              This deletes your account and everything in it. It cannot be
              undone.
            </p>
            <Button
              variant="secondary"
              destructive
              disabled={busy}
              onClick={() =>
                run(account.deleteAccount, "Could not delete the account.")
              }
            >
              Delete my account
            </Button>
            <Button
              variant="plain"
              disabled={busy}
              onClick={() => setConfirming(false)}
            >
              Keep my account
            </Button>
          </div>
        ) : (
          <Button
            variant="plain"
            destructive
            disabled={busy}
            onClick={() => setConfirming(true)}
          >
            Delete account
          </Button>
        )}
      </div>
    </main>
  );
}
