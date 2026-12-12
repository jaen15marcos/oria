import { useEffect, useId, useState } from "react";
import {
  ApiError,
  UNREACHABLE,
  employer,
  type EmployerCompany,
  type PostingStatus,
} from "../api";
import { Button, ButtonLink } from "../components/Button";
import { Skeleton } from "../components/Skeleton";
import { TextField } from "../components/TextField";
import { useToast } from "../components/Toast";
import { Link, navigate } from "../router";
import { Frame } from "./Frame";
import "./Employer.css";
import "./Forms.css";
import { CompanyPeople } from "./CompanyPeople";

const GROUPS: [PostingStatus, string][] = [
  ["published", "Open"],
  ["draft", "Drafts"],
  ["paused", "Paused"],
  ["closed", "Closed"],
];

/** What can be done to a posting from the list, by where it stands, and what to say after. */
const MOVES: Record<PostingStatus, [PostingStatus, string, string][]> = {
  published: [
    ["paused", "Pause", "Paused. It is off the board."],
    ["closed", "Close", "Closed. It is off the board."],
  ],
  paused: [
    ["published", "Resume", "Open again."],
    ["closed", "Close", "Closed."],
  ],
  closed: [["published", "Renew", "Renewed. It is dated today."]],
  draft: [],
};

/**
 * The hiring side: the companies the person acts for, each with its roles by state and how
 * they are doing. A company is checked by oria before any of its roles is shown.
 */
export function Employer({ features }: { features: string[] }) {
  const [companies, setCompanies] = useState<EmployerCompany[]>();
  const [problem, setProblem] = useState<string>();
  const [name, setName] = useState("");
  const [website, setWebsite] = useState("");
  const [description, setDescription] = useState("");
  const about = useId();
  const toast = useToast();

  const fail = (error: unknown) =>
    setProblem(error instanceof ApiError ? error.message : UNREACHABLE);

  useEffect(() => {
    let current = true;
    employer
      .overview()
      .then((loaded) => current && setCompanies(loaded))
      .catch((error: unknown) => {
        if (!current) return;
        fail(error);
        setCompanies([]);
      });
    return () => {
      current = false;
    };
  }, []);

  async function create() {
    setProblem(undefined);
    try {
      setCompanies(
        await employer.createCompany({ name, website, description }),
      );
    } catch (error) {
      fail(error);
    }
  }

  async function move(id: string, to: PostingStatus, done: string) {
    setProblem(undefined);
    try {
      await employer.setStatus(id, to);
      setCompanies(await employer.overview());
      toast({ message: done });
    } catch (error) {
      fail(error);
    }
  }

  async function copy(id: string) {
    setProblem(undefined);
    try {
      const made = await employer.duplicate(id);
      navigate(`/employer/postings/${made.id}`);
    } catch (error) {
      fail(error);
    }
  }

  return (
    <Frame title="Hiring" current="/employer" features={features}>
      {problem && (
        <p className="home-problem" role="alert">
          {problem}
        </p>
      )}
      {companies === undefined ? (
        <Skeleton label="Loading your company" rows={3} />
      ) : companies.length === 0 ? (
        <form
          className="form"
          aria-label="Your company"
          onSubmit={(event) => {
            event.preventDefault();
            void create();
          }}
        >
          <p className="lead-text">
            Post a role and it is shown to the people whose own answers fit it:
            the kind of work, the level, the place. We check every company
            before its roles appear, so candidates can trust who is hiring.
          </p>
          <fieldset className="form-group">
            <legend className="part-heading">Your company</legend>
            <TextField
              label="Company name"
              value={name}
              onChange={setName}
              required
              autoComplete="organization"
            />
            <TextField
              label="Website (https://)"
              type="url"
              value={website}
              onChange={setWebsite}
              placeholder="https://"
            />
            <div className="field">
              <label className="field-label" htmlFor={about}>
                What the company does
              </label>
              <textarea
                id={about}
                className="field-input form-area"
                rows={4}
                value={description}
                onChange={(event) => setDescription(event.target.value)}
              />
            </div>
          </fieldset>
          <div className="form-actions">
            <Button variant="primary" type="submit">
              Continue
            </Button>
          </div>
        </form>
      ) : (
        companies.map((company) => (
          <section
            key={company.id}
            className="employer-company"
            aria-label={company.name}
          >
            <div className="employer-head">
              <h2 className="part-heading">{company.name}</h2>
              <ButtonLink variant="primary" to={`/employer/new/${company.id}`}>
                Post a role
              </ButtonLink>
            </div>
            {!company.verified && (
              <p className="note-text" role="status">
                We are checking this company, which takes a working day or two.
                You can write your roles now; they are published once it is
                verified.
              </p>
            )}
            {company.postings.length === 0 && (
              <p className="note-text">No roles yet.</p>
            )}
            {GROUPS.map(([status, label]) => {
              const postings = company.postings.filter(
                (posting) => posting.status === status,
              );
              if (postings.length === 0) return null;
              return (
                <div key={status} className="employer-group">
                  <h3 className="employer-state">
                    {label} ({postings.length})
                  </h3>
                  <ul className="employer-list" aria-label={`${label} roles`}>
                    {postings.map((posting) => (
                      <li key={posting.id} className="employer-row">
                        <Link
                          className="employer-title"
                          to={`/employer/postings/${posting.id}`}
                        >
                          {posting.title || "Untitled role"}
                        </Link>
                        {status !== "draft" && (
                          <p className="note-text">
                            {posting.views}{" "}
                            {posting.views === 1 ? "view" : "views"} ·{" "}
                            {posting.applications} said they applied
                            {posting.closes_on
                              ? ` · last day ${posting.closes_on}`
                              : ""}
                          </p>
                        )}
                        <div className="form-actions">
                          {MOVES[status].map(([to, word, done]) => (
                            <Button
                              key={to}
                              variant="plain"
                              aria-label={`${word}: ${posting.title}`}
                              onClick={() => void move(posting.id, to, done)}
                            >
                              {word}
                            </Button>
                          ))}
                          <Button
                            variant="plain"
                            aria-label={`Duplicate: ${posting.title}`}
                            onClick={() => void copy(posting.id)}
                          >
                            Duplicate
                          </Button>
                        </div>
                      </li>
                    ))}
                  </ul>
                </div>
              );
            })}
            {company.verified && (
              <CompanyPeople
                company={company.id}
                admin={company.role === "admin"}
              />
            )}
          </section>
        ))
      )}
    </Frame>
  );
}
