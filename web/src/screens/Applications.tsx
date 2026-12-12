import { ListChecks } from "lucide-react";
import { useEffect, useState } from "react";
import {
  ApiError,
  STAGES,
  UNREACHABLE,
  applications as applicationsApi,
  type Application,
  type Stage,
} from "../api";
import { EmptyState } from "../components/EmptyState";
import { Skeleton } from "../components/Skeleton";
import { funnel, share } from "../funnel";
import { navigate } from "../router";
import { Frame } from "./Frame";
import "./Applications.css";

const day = new Intl.DateTimeFormat("en-CA", {
  day: "numeric",
  month: "short",
});
const word = (stage: Stage) =>
  STAGES.find(([key]) => key === stage)?.[1] ?? stage;

/**
 * The person's own rates (spec 3.9), the one that matters most first (spec 13): how many
 * applications they sent led to an interview. Counts, and a share only once there are
 * enough to mean something; nothing before the first one is sent.
 */
function Rates({ list }: { list: Application[] }) {
  const { sent, replied, interview, offer } = funnel(list);
  if (sent === 0) return null;
  const offers =
    offer === 0 ? "" : ` and ${offer} ${offer === 1 ? "an offer" : "offers"}`;
  return (
    <section className="rates" aria-label="How your applications went">
      <p className="rates-figure">{share(interview, sent)}</p>
      <p className="rates-words">
        {sent === 1 ? "application" : "applications"} you sent led to an
        interview. {replied} had a reply{offers}.
      </p>
    </section>
  );
}

/**
 * The person's applications: how many stand at each stage, then each one with its stage,
 * which the person moves, and the date of every change. The stage is their own word: the
 * product sends nothing and never says that it did.
 */
export function Applications({ features }: { features: string[] }) {
  const [list, setList] = useState<Application[]>();
  const [problem, setProblem] = useState<string>();

  useEffect(() => {
    let current = true;
    applicationsApi
      .list()
      .then((loaded) => current && setList(loaded.applications))
      .catch((error: unknown) => {
        if (!current) return;
        setProblem(error instanceof ApiError ? error.message : UNREACHABLE);
        setList([]);
      });
    return () => {
      current = false;
    };
  }, []);

  async function move(id: string, stage: Stage) {
    setProblem(undefined);
    try {
      setList((await applicationsApi.setStage(id, stage)).applications);
    } catch (error) {
      setProblem(error instanceof ApiError ? error.message : UNREACHABLE);
    }
  }

  return (
    <Frame title="Applications" current="/applications" features={features}>
      {problem && (
        <p className="home-problem" role="alert">
          {problem}
        </p>
      )}
      {list === undefined ? (
        <Skeleton label="Loading your applications" rows={3} />
      ) : list.length === 0 ? (
        <EmptyState
          icon={<ListChecks />}
          title="No applications yet"
          help="When you apply for a role, say so on its match. It is kept here with its stage and the date of each change."
          action={{ label: "See your matches", onClick: () => navigate("/") }}
        />
      ) : (
        <>
          <Rates list={list} />
          <dl className="stage-counts" aria-label="Applications by stage">
            {STAGES.map(([key, label]) => (
              <div key={key}>
                <dt>{label}</dt>
                <dd>{list.filter((one) => one.stage === key).length}</dd>
              </div>
            ))}
          </dl>
          <ul className="applications" aria-label="Your applications">
            {list.map((one) => (
              <li key={one.id} className="application">
                <h2 className="match-title">{one.title}</h2>
                <p className="match-where">
                  {one.employer}
                  {one.posting_open ? "" : " · The posting has closed"}
                </p>
                <label className="stage-field">
                  <span>Stage</span>
                  <select
                    value={one.stage}
                    aria-label={`Stage: ${one.title}`}
                    onChange={(event) =>
                      void move(one.id, event.target.value as Stage)
                    }
                  >
                    {STAGES.map(([key, label]) => (
                      <option key={key} value={key}>
                        {label}
                      </option>
                    ))}
                  </select>
                </label>
                {one.sent_cv && (
                  <details className="application-cv">
                    <summary>The CV you sent</summary>
                    {one.sent_cv.sections.map((section, index) => (
                      <section key={index}>
                        <h3 className="part-heading">{section.heading}</h3>
                        <ul>
                          {section.claims.map((claim, n) => (
                            <li key={n}>{claim.text}</li>
                          ))}
                        </ul>
                      </section>
                    ))}
                  </details>
                )}
                <p className="application-history">
                  {one.history
                    .map(
                      (change) =>
                        `${word(change.stage)} ${day.format(new Date(change.at))}`,
                    )
                    .join(" · ")}
                </p>
              </li>
            ))}
          </ul>
        </>
      )}
    </Frame>
  );
}
