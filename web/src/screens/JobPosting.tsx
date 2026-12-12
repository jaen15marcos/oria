import type { PostedJob, PostingDetails } from "../api";
import "./Forms.css";
import "./JobPosting.css";

const figure = new Intl.NumberFormat("en-CA", { maximumFractionDigits: 0 });
/** A year's pay with its currency said in letters: "$110,000 CAD". */
const amount = (pay: number, currency: string) =>
  `$${figure.format(pay)} ${currency}`;

export const EMPLOYMENT: Record<PostingDetails["employment_type"], string> = {
  full_time: "Full-time",
  part_time: "Part-time",
  contract: "Contract",
  internship: "Internship",
  temporary: "Temporary",
};

export const WORKPLACE: Record<PostingDetails["workplace"], string> = {
  remote: "Remote",
  hybrid: "Hybrid",
  on_site: "On site",
};

function pay(details: PostingDetails): string | undefined {
  const { pay_min: low, pay_max: high, currency } = details;
  if (low !== null && high !== null)
    return `$${figure.format(low)} to ${amount(high, currency)} a year`;
  if (high !== null) return `up to ${amount(high, currency)} a year`;
  if (low !== null) return `from ${amount(low, currency)} a year`;
  return undefined;
}

function Part({ title, lines }: { title: string; lines: string[] }) {
  const said = lines.filter((line) => line.trim() !== "");
  if (said.length === 0) return null;
  return (
    <section>
      <h2 className="part-heading">{title}</h2>
      <ul className="posting-lines">
        {said.map((line, index) => (
          <li key={index}>{line}</li>
        ))}
      </ul>
    </section>
  );
}

/**
 * A role an employer posted on oria, as a candidate reads it: who posted it, the facts, the
 * description, and how to apply. The application goes to the employer, where they said:
 * oria sends nothing.
 */
export function JobPosting({
  details,
  company,
}: {
  details: PostingDetails;
  company: PostedJob["company"];
}) {
  const facts = [
    EMPLOYMENT[details.employment_type],
    WORKPLACE[details.workplace],
    details.location,
    pay(details),
    details.min_years ? `${details.min_years} or more years` : "",
    details.vacancies > 1 ? `${details.vacancies} openings` : "",
  ].filter(Boolean);
  return (
    <article className="posting">
      {/* Always said: this is the employer's own posting, not one read off a careers site. */}
      <p className="note-text">
        Posted on oria by {company.name}
        {company.verified ? "" : ". This company has not been verified yet"}
      </p>
      <p className="posting-facts">{facts.join(" · ")}</p>
      {/* The two statements a public posting carries (spec 4); unsaid on older drafts. */}
      {details.existing_vacancy !== null && (
        <p className="note-text">
          {details.existing_vacancy
            ? "This posting is for a role open now."
            : "No role is open now: this posting gathers people for roles to come."}
        </p>
      )}
      {details.uses_ai !== null && (
        <p className="note-text">
          {details.uses_ai
            ? `${company.name} uses AI to screen, assess or select applicants.`
            : `${company.name} does not use AI to screen, assess or select applicants.`}
        </p>
      )}
      <p className="posting-text">{details.overview}</p>
      <Part title="What you will do" lines={details.responsibilities} />
      <Part title="What the role requires" lines={details.required} />
      <Part title="Good to have" lines={details.preferred} />
      <Part title="Skills" lines={details.skills} />
      <Part
        title="Education and certifications"
        lines={[details.education, ...details.certifications]}
      />
      <Part title="Pay and benefits" lines={[details.benefits]} />
      <section>
        <h2 className="part-heading">How to apply</h2>
        {details.instructions && (
          <p className="posting-text">{details.instructions}</p>
        )}
        {details.deadline && (
          <p className="note-text">Apply by {details.deadline}.</p>
        )}
        {details.apply_to &&
          (details.apply_by === "link" ? (
            <a
              className="button button-primary"
              href={details.apply_to}
              target="_blank"
              rel="noopener noreferrer"
            >
              Apply on the employer&apos;s site
            </a>
          ) : (
            <a
              className="button button-primary"
              href={`mailto:${details.apply_to}`}
            >
              Email your application
            </a>
          ))}
        {details.contact && (
          <p className="note-text">Questions: {details.contact}</p>
        )}
      </section>
      <Part title="They will ask you" lines={details.questions} />
      {(company.description || company.website) && (
        <section>
          <h2 className="part-heading">About {company.name}</h2>
          {company.description && (
            <p className="posting-text">{company.description}</p>
          )}
          {company.website && (
            <a
              className="posting-site"
              // A company oria already knew may be recorded by its domain alone.
              href={
                company.website.startsWith("https://")
                  ? company.website
                  : `https://${company.website}`
              }
              target="_blank"
              rel="noopener noreferrer"
            >
              {company.website.replace("https://", "")}
            </a>
          )}
        </section>
      )}
    </article>
  );
}
