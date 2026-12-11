import type { CvContact, CvContent } from "../api";
import { HEADINGS, format as formatOf, type SectionKey } from "./formats";
import "./CvSheet.css";

const MONTHS = [
  "Jan",
  "Feb",
  "Mar",
  "Apr",
  "May",
  "Jun",
  "Jul",
  "Aug",
  "Sep",
  "Oct",
  "Nov",
  "Dec",
];

/** "2022-03" as "Mar 2022"; a bare year or anything else as it is written. */
function when(date: string): string {
  if (date === "present") return "Present";
  const [year, month] = date.split("-");
  const name = MONTHS[Number(month) - 1];
  return name && year ? `${name} ${year}` : date;
}

/** The time a role lasted, as a CV writes it: "Mar 2022 – Present". */
export function period(start?: string | null, end?: string | null): string {
  return [start, end]
    .filter((date): date is string => Boolean(date))
    .map(when)
    .join(" – ");
}

function Lines({ lines }: { lines: string[] }) {
  if (lines.length === 0) return null;
  return (
    <ul className="cv-lines">
      {lines.map((line, index) => (
        <li key={index}>{line}</li>
      ))}
    </ul>
  );
}

function Entry({
  title,
  org,
  dates,
  lines = [],
}: {
  title: string;
  org?: string | null;
  dates?: string;
  lines?: string[];
}) {
  return (
    <div className="cv-entry">
      <div className="cv-entry-head">
        <h4 className="cv-title">{title}</h4>
        {org ? <span className="cv-org">{org}</span> : null}
        {dates ? <span className="cv-dates">{dates}</span> : null}
      </div>
      <Lines lines={lines} />
    </div>
  );
}

/** One section's content, or null when the CV has nothing for it: no empty headings. */
function body(key: SectionKey, cv: CvContent) {
  switch (key) {
    case "summary":
      return cv.summary ? <p>{cv.summary}</p> : null;
    case "experience":
      return cv.experience.length > 0
        ? cv.experience.map((job, index) => (
            <Entry
              key={index}
              title={job.title}
              org={job.employer}
              dates={period(job.start, job.end)}
              lines={job.lines}
            />
          ))
        : null;
    case "education":
      return cv.education.length > 0
        ? cv.education.map((school, index) => (
            <Entry
              key={index}
              title={school.credential || school.institution}
              org={school.credential ? school.institution : null}
              dates={school.year ?? undefined}
            />
          ))
        : null;
    case "skills":
      return cv.skills.length > 0 ? (
        <ul className="cv-skill-list">
          {cv.skills.map((skill, index) => (
            <li key={index}>{skill}</li>
          ))}
        </ul>
      ) : null;
    case "projects":
      return cv.projects.length > 0
        ? cv.projects.map((project, index) => (
            <Entry key={index} title={project.name} lines={project.lines} />
          ))
        : null;
  }
}

/**
 * A CV on its page, in one of the eight formats. Every format draws the same content and
 * the same details: nothing is added, reworded or left out by a format. The page is the
 * same drawing at any width, so the small previews and the printed sheet cannot differ.
 */
export function CvSheet({
  content,
  contact,
  format,
}: {
  content: CvContent;
  contact: CvContact;
  format: string;
}) {
  const chosen = formatOf(format);
  const section = (key: SectionKey) => {
    const inside = body(key, content);
    return inside ? (
      <section key={key} className={`cv-section cv-${key}`}>
        <h3 className="cv-heading">
          {chosen.headings?.[key] ?? HEADINGS[key]}
        </h3>
        <div className="cv-section-body">{inside}</div>
      </section>
    ) : null;
  };
  const details = [
    contact.email,
    contact.phone,
    contact.location,
    contact.link,
  ].filter(Boolean);
  const reach = (
    <p className="cv-contact">
      {details.map((detail) => (
        <span key={detail}>{detail}</span>
      ))}
    </p>
  );
  // A name not given yet is asked for on the page itself, where it will stand.
  const name = <h2 className="cv-name">{contact.name || "Your name"}</h2>;
  return (
    <div className="cv-page">
      <div className="cv">
        <article
          className={`cv-body cv-${chosen.key}`}
          aria-label={`Your CV, ${chosen.name} format`}
        >
          {chosen.aside ? (
            <div className="cv-columns">
              <div className="cv-main">
                <header className="cv-head">{name}</header>
                {chosen.main.map(section)}
              </div>
              <aside className="cv-aside">
                <section className="cv-section">
                  <h3 className="cv-heading">Contact</h3>
                  {reach}
                </section>
                {chosen.aside.map(section)}
              </aside>
            </div>
          ) : (
            <>
              <header className="cv-head">
                {name}
                {reach}
              </header>
              {chosen.main.map(section)}
            </>
          )}
        </article>
      </div>
    </div>
  );
}
