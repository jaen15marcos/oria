import type { Mark, Match } from "../api";
import { Button } from "../components/Button";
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

/**
 * Matches as a list: title, where and pay, then the reason. Never a score (spec 3.4). With
 * `onMark`, each role can be kept or turned down; without it the list only shows.
 */
export function MatchList({
  matches,
  label,
  onMark,
}: {
  matches: Match[];
  label: string;
  onMark?: (id: string, mark: Mark) => void;
}) {
  return (
    <ul className="matches" aria-label={label}>
      {matches.map((match) => (
        <li key={match.id} className="match">
          <h2 className="match-title">{match.title}</h2>
          <p className="match-where">{where(match)}</p>
          <p className="match-reason">{match.reason}</p>
          {match.via ? <p className="match-via">Jobs by {match.via}</p> : null}
          <div className="match-actions">
            <a
              className="button button-secondary"
              href={match.url}
              target="_blank"
              rel="noopener noreferrer"
            >
              View the posting
            </a>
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
          </div>
        </li>
      ))}
    </ul>
  );
}
