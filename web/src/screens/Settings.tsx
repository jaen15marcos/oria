import { ChevronLeft } from "lucide-react";
import { useState } from "react";
import {
  ApiError,
  UNREACHABLE,
  account,
  type Profile,
  type User,
} from "../api";
import { Button } from "../components/Button";
import {
  GroupedList,
  GroupedListRow,
  GroupedListSwitch,
} from "../components/GroupedList";
import { NavigationBar } from "../components/NavigationBar";
import { Sheet } from "../components/Sheet";
import { TextField } from "../components/TextField";
import { Link } from "../router";
import { ANSWERS, CV_STEP } from "./Answers";
import "./Settings.css";

/**
 * The account, away from the matches (Apple's guidelines: rarely changed options live in a
 * settings area, not on the main screen): the address, the emails, the person's data,
 * signing out, deleting the account.
 */
export function Settings({
  user,
  profile,
  emails,
  onEmails,
  onSignedOut,
}: {
  user: User;
  /** The answers to the questions: each can be changed from here. */
  profile: Profile;
  /** Whether emails are on, and how the app is told of a change that was saved. */
  emails: boolean;
  onEmails: (on: boolean) => void;
  onSignedOut: () => void;
}) {
  const [emailsOn, setEmailsOn] = useState(emails);
  const [busy, setBusy] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [typed, setTyped] = useState("");
  const [problem, setProblem] = useState<string>();

  async function toggleEmails(next: boolean) {
    setEmailsOn(next);
    setProblem(undefined);
    try {
      await account.emails(next);
      onEmails(next);
    } catch (error) {
      setEmailsOn(!next);
      setProblem(error instanceof ApiError ? error.message : UNREACHABLE);
    }
  }

  /** Signing out and deleting both end the session: back to sign-in when they succeed. */
  async function leave(action: () => Promise<unknown>, fallback: string) {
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

  // Typed as people type: capitals and spaces around it do not matter.
  const confirmed = typed.trim().toLowerCase() === user.email.toLowerCase();

  return (
    <main className="settings">
      <title>Settings</title>
      <NavigationBar
        title="Settings"
        leading={
          <Link to="/">
            <ChevronLeft aria-hidden="true" />
            Matches
          </Link>
        }
      />
      <div className="settings-column">
        {problem && !deleting && (
          <p className="settings-problem" role="alert">
            {problem}
          </p>
        )}
        <GroupedList header="Account">
          <GroupedListRow title="Email" detail={user.email} stacked />
        </GroupedList>
        <GroupedList
          header="Your answers"
          footer="Change one and your matches follow on your next visit."
        >
          {ANSWERS.map(({ step, title, value }) => (
            <GroupedListRow
              key={step}
              title={title}
              detail={value(profile)}
              href={`/settings/answers/${step}`}
              stacked
            />
          ))}
        </GroupedList>
        <GroupedList
          header="Your CV"
          footer="A new one takes the place of the one you gave."
        >
          <GroupedListRow
            title="Add a new CV"
            href={`/settings/answers/${CV_STEP}`}
          />
        </GroupedList>
        <GroupedList
          header="Emails"
          footer="A summary every two weeks while you use the app. If you are away, one reminder after 3 days and one after 7, then none."
        >
          <GroupedListSwitch
            title="Email me"
            checked={emailsOn}
            onChange={(next) => void toggleEmails(next)}
          />
        </GroupedList>
        <GroupedList
          header="Your data"
          footer="Everything held about you, as one file."
        >
          <GroupedListRow
            title="Download my data"
            href={account.exportUrl}
            download
          />
        </GroupedList>
        <GroupedList>
          <GroupedListRow
            title="Sign out"
            disabled={busy}
            onClick={() => void leave(account.signOut, "Could not sign out.")}
          />
        </GroupedList>
        <GroupedList>
          <GroupedListRow
            title="Delete account"
            destructive
            disabled={busy}
            onClick={() => {
              setTyped("");
              setProblem(undefined);
              setDeleting(true);
            }}
          />
        </GroupedList>
      </div>
      <Sheet open={deleting} onOpenChange={setDeleting} title="Delete account">
        <form
          className="settings-delete"
          onSubmit={(event) => {
            event.preventDefault();
            if (confirmed && !busy) {
              void leave(
                () => account.deleteAccount(typed),
                "Could not delete the account.",
              );
            }
          }}
        >
          <p>
            This deletes your account, your CV and your matches. It cannot be
            undone.
          </p>
          <TextField
            label={`Type ${user.email} to confirm`}
            type="email"
            name="confirm-email"
            autoComplete="off"
            value={typed}
            onChange={setTyped}
          />
          {problem && (
            <p className="settings-problem" role="alert">
              {problem}
            </p>
          )}
          <Button
            variant="secondary"
            destructive
            type="submit"
            disabled={!confirmed || busy}
          >
            {busy ? "Deleting…" : "Delete my account"}
          </Button>
          <Button
            variant="plain"
            disabled={busy}
            onClick={() => setDeleting(false)}
          >
            Keep my account
          </Button>
        </form>
      </Sheet>
    </main>
  );
}
