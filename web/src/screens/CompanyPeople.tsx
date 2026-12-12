import { useEffect, useId, useState } from "react";
import {
  ApiError,
  UNREACHABLE,
  employer,
  type CompanyPeople as People,
  type Invite,
} from "../api";
import { Button } from "../components/Button";
import "./Forms.css";

const ROLE = { admin: "Admin", recruiter: "Recruiter" } as const;

/**
 * Who acts for a verified company, and, for its admins, a link to invite a colleague (step
 * 47). The link is shown once; oria emails nothing, the admin sends it themselves.
 */
export function CompanyPeople({
  company,
  admin,
}: {
  company: string;
  admin: boolean;
}) {
  const [people, setPeople] = useState<People>();
  const [role, setRole] = useState<"admin" | "recruiter">("recruiter");
  const [made, setMade] = useState<Invite>();
  const [problem, setProblem] = useState<string>();
  const [copied, setCopied] = useState(false);
  const heading = useId();
  const choice = useId();
  const linkField = useId();

  const said = (error: unknown) =>
    setProblem(error instanceof ApiError ? error.message : UNREACHABLE);

  useEffect(() => {
    let current = true;
    employer
      .people(company)
      .then((loaded) => current && setPeople(loaded))
      .catch((error: unknown) => current && said(error));
    return () => {
      current = false;
    };
  }, [company]);

  async function invite() {
    setProblem(undefined);
    setCopied(false);
    try {
      setMade(await employer.invite(company, role));
      setPeople(await employer.people(company));
    } catch (error) {
      said(error);
    }
  }

  async function withdraw(id: string) {
    setProblem(undefined);
    try {
      await employer.withdraw(id);
      if (made?.id === id) setMade(undefined);
      setPeople(await employer.people(company));
    } catch (error) {
      said(error);
    }
  }

  const link = made
    ? `${window.location.origin}/employer/join/${made.token}`
    : undefined;
  return (
    <div className="employer-group" aria-labelledby={heading} role="group">
      <h3 className="employer-state" id={heading}>
        People
      </h3>
      {people && (
        <ul className="employer-list" aria-label="People who act for it">
          {people.members.map((member) => (
            <li key={member.email} className="employer-row">
              <p>
                {member.email} · {ROLE[member.role]}
                {member.status === "pending" ? " · waiting for oria" : ""}
              </p>
            </li>
          ))}
        </ul>
      )}
      {admin && (
        <div className="form-group">
          <div className="field">
            <label className="field-label" htmlFor={choice}>
              Invite a colleague as
            </label>
            <select
              id={choice}
              className="posting-select"
              value={role}
              onChange={(event) =>
                setRole(event.target.value as "admin" | "recruiter")
              }
            >
              <option value="recruiter">
                Recruiter: writes and manages roles
              </option>
              <option value="admin">Admin: also invites colleagues</option>
            </select>
          </div>
          <div className="form-actions">
            <Button variant="secondary" onClick={() => void invite()}>
              Make an invitation link
            </Button>
          </div>
          {link && made && (
            <div className="field">
              <label className="field-label" htmlFor={linkField}>
                Send this link to your colleague. It works once, until{" "}
                {made.expires_on}, and is not shown again.
              </label>
              <input
                id={linkField}
                className="field-input"
                readOnly
                value={link}
                onFocus={(event) => event.target.select()}
              />
              <div className="form-actions">
                <Button
                  variant="plain"
                  onClick={() =>
                    void navigator.clipboard
                      ?.writeText(link)
                      .then(() => setCopied(true))
                      .catch(() => undefined)
                  }
                >
                  {copied ? "Copied" : "Copy the link"}
                </Button>
              </div>
            </div>
          )}
          {people && people.invites.length > 0 && (
            <ul className="employer-list" aria-label="Open invitations">
              {people.invites.map((open) => (
                <li key={open.id} className="employer-row">
                  <p className="note-text">
                    {ROLE[open.role]} invitation, open until {open.expires_on}
                  </p>
                  <div className="form-actions">
                    <Button
                      variant="plain"
                      aria-label={`Withdraw the ${ROLE[open.role].toLowerCase()} invitation open until ${open.expires_on}`}
                      onClick={() => void withdraw(open.id)}
                    >
                      Withdraw
                    </Button>
                  </div>
                </li>
              ))}
            </ul>
          )}
        </div>
      )}
      {problem && (
        <p className="home-problem" role="alert">
          {problem}
        </p>
      )}
    </div>
  );
}
