import { Search } from "lucide-react";
import { useEffect, useState } from "react";
import {
  ApiError,
  UNREACHABLE,
  account,
  matches as matchesApi,
  type Matches,
  type User,
} from "../api";
import { Button } from "../components/Button";
import { EmptyState } from "../components/EmptyState";
import { MatchList } from "./MatchList";
import "./Auth.css";
import "./Matches.css";

/** Everything oria holds about the person, as one JSON file (objective 30). */
const EXPORT_URL = "/api/v1/me/export";

/** The signed-in home: today's matches with their reasons, then the account. */
export function Home({
  user,
  reminders,
  onSignedOut,
}: {
  user: User;
  reminders: boolean;
  onSignedOut: () => void;
}) {
  const [found, setFound] = useState<Matches>();
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [remind, setRemind] = useState(reminders);
  const [problem, setProblem] = useState<string>();

  async function look() {
    setProblem(undefined);
    try {
      setFound(await matchesApi.refresh());
    } catch (error) {
      setProblem(error instanceof ApiError ? error.message : UNREACHABLE);
    }
  }

  useEffect(() => {
    let current = true;
    matchesApi
      .refresh()
      .then((next) => current && setFound(next))
      .catch(
        (error: unknown) =>
          current &&
          setProblem(error instanceof ApiError ? error.message : UNREACHABLE),
      );
    return () => {
      current = false;
    };
  }, []);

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

  async function toggleReminders(next: boolean) {
    setRemind(next);
    try {
      await matchesApi.reminders(next);
    } catch (error) {
      setRemind(!next);
      setProblem(error instanceof ApiError ? error.message : UNREACHABLE);
    }
  }

  return (
    <main className="home">
      <div className="home-column">
        <header className="auth-header">
          <h1 className="auth-title">Your matches</h1>
          <p className="auth-lead">
            Your agent looks every day. Signed in as {user.email}.
          </p>
        </header>
        {problem && (
          <p className="auth-problem" role="alert">
            {problem}
          </p>
        )}
        {found === undefined ? (
          <p className="auth-lead" aria-busy="true">
            Looking for roles that fit…
          </p>
        ) : found.matches.length === 0 ? (
          <EmptyState
            icon={<Search />}
            title="No roles fit yet"
            help="New postings arrive every few hours. Look again tomorrow."
            action={{ label: "Look again", onClick: () => void look() }}
          />
        ) : (
          <MatchList matches={found.matches} label="Roles that fit you" />
        )}
        <section className="home-settings" aria-label="Account">
          <label className="home-check">
            <input
              type="checkbox"
              checked={remind}
              onChange={(event) => void toggleReminders(event.target.checked)}
            />
            Email me if I am away (after 3 days and after 7)
          </label>
          <a className="home-export" href={EXPORT_URL} download>
            Download my data
          </a>
          <Button
            variant="secondary"
            onClick={() => run(account.signOut, "Could not sign out.")}
            disabled={busy}
          >
            Sign out
          </Button>
          {confirming ? (
            <div
              className="auth-header"
              role="group"
              aria-label="Delete account"
            >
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
        </section>
      </div>
    </main>
  );
}
