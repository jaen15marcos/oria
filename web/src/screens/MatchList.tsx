import type { Match } from "../api";
import "../components/Button.css";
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

/** Matches as a list: title, where and pay, then the reason. Never a score (spec 3.4). */
export function MatchList({
  matches,
  label,
}: {
  matches: Match[];
  label: string;
}) {
  return (
    <ul className="matches" aria-label={label}>
      {matches.map((match) => (
        <li key={match.id} className="match">
          <h2 className="match-title">{match.title}</h2>
          <p className="match-where">{where(match)}</p>
          <p className="match-reason">{match.reason}</p>
          {match.via ? <p className="match-via">Jobs by {match.via}</p> : null}
          <a
            className="button button-secondary"
            href={match.url}
            target="_blank"
            rel="noopener noreferrer"
          >
            View the posting
          </a>
        </li>
      ))}
    </ul>
  );
}
