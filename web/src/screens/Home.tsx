import { useState } from "react";
import { ApiError, account, type User } from "../api";
import { Button } from "../components/Button";
import "./Auth.css";

/** Where a signed-in user lands until the questions (M1-03) take this place. */
export function Home({
  user,
  onSignedOut,
}: {
  user: User;
  onSignedOut: () => void;
}) {
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string>();

  async function signOut() {
    setBusy(true);
    try {
      await account.signOut();
      onSignedOut();
    } catch (error) {
      setProblem(
        error instanceof ApiError ? error.message : "Could not sign out.",
      );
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
        <Button variant="secondary" onClick={signOut} disabled={busy}>
          Sign out
        </Button>
      </div>
    </main>
  );
}
