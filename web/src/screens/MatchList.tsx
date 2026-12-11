import type { Mark, Match } from "../api";
import { Button } from "../components/Button";
import { Link } from "../router";
import "./Matches.css";

const money = new Intl.NumberFormat("en-CA", {
  style: "currency",
  currency: "CAD",
  maximumFractionDigits: 0,
});

function where(match: Match): string {
  const parts = [
    match.employer,
    match.remote ? "Remote in Canada" : match.location,
  ];
  if (match.pay_max !== null) {
    parts.push(
      match.pay_min !== null
        ? `${money.format(match.pay_min)} to ${money.format(match.pay_max)}`
        : `up to ${money.format(match.pay_max)}`,
    );
  }
  return parts.join(" · ");
}

/** "Wealthsimple's", but "Achievers'": a name that ends in s takes the apostrophe alone. */
export function possessive(name: string): string {
  return /s$/i.test(name) ? `${name}'` : `${name}'s`;
}

/** Where the posting came from, in a few words: a person can always tell the two apart. */
function source(match: Match): string | undefined {
  if (match.via) return `Jobs by ${match.via}`;
  if (match.origin === "employer") return `Posted on oria by ${match.employer}`;
  if (match.origin === "careers")
    return `From ${possessive(match.employer)} own careers site`;
  return undefined;
}

/**
 * Matches as a list: title, where and pay, then the reason. Never a score (spec 3.4). With
 * `onMark`, each role can be kept or turned down; with `onApplied`, the person can say they
 * applied; with `prepare`, a CV can be written for it; without any the list only shows.
 */
export function MatchList({
  matches,
  label,
  onMark,
  onApplied,
  prepare = false,
}: {
  matches: Match[];
  label: string;
  onMark?: (id: string, mark: Mark) => void;
  onApplied?: (id: string) => void;
  prepare?: boolean;
}) {
  return (
    <ul className="matches" aria-label={label}>
      {matches.map((match) => (
        <li key={match.id} className="match">
          <h2 className="match-title">{match.title}</h2>
          <p className="match-where">{where(match)}</p>
          <p className="match-reason">{match.reason}</p>
          {source(match) ? <p className="match-via">{source(match)}</p> : null}
          <div className="match-actions">
            <a
              className="button button-secondary"
              href={match.url}
              target="_blank"
              rel="noopener noreferrer"
            >
              View the posting
            </a>
            {prepare && (
              <Link
                className="button button-plain"
                to={`/matches/${encodeURIComponent(match.id)}/cv`}
                aria-label={`A CV for this role: ${match.title}`}
              >
                A CV for this role
              </Link>
            )}
            {onMark && (
              <>
                {/* Each button names its role: a list has one of each per match. */}
                <Button
                  variant="plain"
                  aria-pressed={match.saved}
                  aria-label={`${match.saved ? "Saved" : "Save"}: ${match.title}`}
                  onClick={() =>
                    onMark(match.id, match.saved ? "none" : "saved")
                  }
                >
                  {match.saved ? "Saved" : "Save"}
                </Button>
                <Button
                  variant="plain"
                  aria-label={`Not for me: ${match.title}`}
                  onClick={() => onMark(match.id, "dismissed")}
                >
                  Not for me
                </Button>
              </>
            )}
            {onApplied &&
              (match.applied ? (
                <Link
                  className="button button-plain"
                  to="/applications"
                  aria-label={`Applied: ${match.title}. See your applications`}
                >
                  Applied
                </Link>
              ) : (
                <Button
                  variant="plain"
                  aria-label={`I applied: ${match.title}`}
                  onClick={() => onApplied(match.id)}
                >
                  I applied
                </Button>
              ))}
          </div>
        </li>
      ))}
    </ul>
  );
}
