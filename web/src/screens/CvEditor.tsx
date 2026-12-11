import { useId, useState } from "react";
import type { Cv, CvContact, CvContent } from "../api";
import { Button } from "../components/Button";
import { TextField } from "../components/TextField";
import "./Forms.css";

type Change = { contact?: CvContact; content?: CvContent | null };

/** A field of several lines, labelled like a text field. */
function Area({
  label,
  value,
  onChange,
  rows,
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  rows: number;
}) {
  const id = useId();
  return (
    <div className="field">
      <label className="field-label" htmlFor={id}>
        {label}
      </label>
      <textarea
        id={id}
        className="field-input form-area"
        rows={rows}
        value={value}
        onChange={(event) => onChange(event.target.value)}
      />
    </div>
  );
}

/**
 * The content of the CV and the details that head it, as fields. What is written here is
 * the person's own: nothing rewrites it. It changes this document only, in all eight
 * formats at once.
 */
export function CvEditor({
  cv,
  onSave,
  onCancel,
}: {
  cv: Cv;
  onSave: (change: Change) => Promise<void>;
  onCancel: () => void;
}) {
  const [contact, setContact] = useState(cv.contact);
  const [content, setContent] = useState(cv.content);
  const [busy, setBusy] = useState(false);

  const detail = (key: keyof CvContact) => (value: string) =>
    setContact({ ...contact, [key]: value });
  const job = (index: number, change: Partial<CvContent["experience"][0]>) =>
    setContent({
      ...content,
      experience: content.experience.map((one, at) =>
        at === index ? { ...one, ...change } : one,
      ),
    });
  const school = (index: number, change: Partial<CvContent["education"][0]>) =>
    setContent({
      ...content,
      education: content.education.map((one, at) =>
        at === index ? { ...one, ...change } : one,
      ),
    });
  const project = (index: number, change: Partial<CvContent["projects"][0]>) =>
    setContent({
      ...content,
      projects: content.projects.map((one, at) =>
        at === index ? { ...one, ...change } : one,
      ),
    });

  async function save(change: Change) {
    setBusy(true);
    await onSave(change);
    setBusy(false);
  }

  /** What was typed, tidied: no empty lines, no entry without a name. */
  function tidy(): CvContent {
    return {
      summary: content.summary?.trim() || null,
      experience: content.experience
        .filter((one) => one.title.trim() || one.employer.trim())
        .map((one) => ({
          ...one,
          title: one.title.trim(),
          employer: one.employer.trim(),
          start: one.start?.trim() || null,
          end: one.end?.trim() || null,
          lines: one.lines.map((line) => line.trim()).filter(Boolean),
        })),
      education: content.education
        .filter((one) => one.institution.trim())
        .map((one) => ({
          institution: one.institution.trim(),
          credential: one.credential?.trim() || null,
          year: one.year?.trim() || null,
        })),
      skills: content.skills.map((skill) => skill.trim()).filter(Boolean),
      projects: content.projects
        .filter((one) => one.name.trim())
        .map((one) => ({
          name: one.name.trim(),
          lines: one.lines.map((line) => line.trim()).filter(Boolean),
        })),
    };
  }

  return (
    <form
      className="form"
      aria-label="Edit your CV"
      onSubmit={(event) => {
        event.preventDefault();
        const next = tidy();
        // Only the details changed: the content stays "as read from your CV".
        const same = JSON.stringify(next) === JSON.stringify(cv.content);
        void save(same ? { contact } : { contact, content: next });
      }}
    >
      <p className="lead-text">
        These are your words. Change them here and every format follows.
      </p>
      <fieldset className="form-group">
        <legend className="part-heading">Your details</legend>
        <TextField
          label="Name"
          value={contact.name}
          onChange={detail("name")}
          autoComplete="name"
        />
        <TextField
          label="Email"
          type="email"
          value={contact.email}
          onChange={detail("email")}
          autoComplete="email"
        />
        <TextField
          label="Phone"
          type="tel"
          value={contact.phone}
          onChange={detail("phone")}
          autoComplete="tel"
        />
        <TextField
          label="City"
          value={contact.location}
          onChange={detail("location")}
        />
        <TextField
          label="Link (a site or a profile)"
          value={contact.link}
          onChange={detail("link")}
        />
      </fieldset>

      <fieldset className="form-group">
        <legend className="part-heading">Profile</legend>
        <Area
          label="A few sentences about you"
          rows={4}
          value={content.summary ?? ""}
          onChange={(summary) => setContent({ ...content, summary })}
        />
      </fieldset>

      <fieldset className="form-group">
        <legend className="part-heading">Experience</legend>
        {content.experience.map((one, index) => (
          <div
            key={index}
            className="form-item"
            role="group"
            aria-label={`Role ${index + 1}`}
          >
            <TextField
              label="Title"
              value={one.title}
              onChange={(title) => job(index, { title })}
            />
            <TextField
              label="Employer"
              value={one.employer}
              onChange={(employer) => job(index, { employer })}
            />
            <div className="form-pair">
              <TextField
                label="From (year, or year and month)"
                value={one.start ?? ""}
                onChange={(start) => job(index, { start })}
              />
              <TextField
                label="To (or: present)"
                value={one.end ?? ""}
                onChange={(end) => job(index, { end })}
              />
            </div>
            <Area
              label="What you did, one line each"
              rows={4}
              value={one.lines.join("\n")}
              onChange={(text) => job(index, { lines: text.split("\n") })}
            />
            <Button
              variant="plain"
              destructive
              onClick={() =>
                setContent({
                  ...content,
                  experience: content.experience.filter(
                    (_, at) => at !== index,
                  ),
                })
              }
            >
              Remove this role
            </Button>
          </div>
        ))}
        <Button
          variant="secondary"
          onClick={() =>
            setContent({
              ...content,
              experience: [
                ...content.experience,
                { title: "", employer: "", start: "", end: "", lines: [] },
              ],
            })
          }
        >
          Add a role
        </Button>
      </fieldset>

      <fieldset className="form-group">
        <legend className="part-heading">Education</legend>
        {content.education.map((one, index) => (
          <div
            key={index}
            className="form-item"
            role="group"
            aria-label={`Education ${index + 1}`}
          >
            <TextField
              label="Degree or certificate"
              value={one.credential ?? ""}
              onChange={(credential) => school(index, { credential })}
            />
            <div className="form-pair">
              <TextField
                label="School"
                value={one.institution}
                onChange={(institution) => school(index, { institution })}
              />
              <TextField
                label="Year"
                value={one.year ?? ""}
                onChange={(year) => school(index, { year })}
              />
            </div>
            <Button
              variant="plain"
              destructive
              onClick={() =>
                setContent({
                  ...content,
                  education: content.education.filter((_, at) => at !== index),
                })
              }
            >
              Remove this entry
            </Button>
          </div>
        ))}
        <Button
          variant="secondary"
          onClick={() =>
            setContent({
              ...content,
              education: [
                ...content.education,
                { institution: "", credential: "", year: "" },
              ],
            })
          }
        >
          Add education
        </Button>
      </fieldset>

      <fieldset className="form-group">
        <legend className="part-heading">Skills</legend>
        <Area
          label="One on each line"
          rows={6}
          value={content.skills.join("\n")}
          onChange={(text) =>
            setContent({ ...content, skills: text.split("\n") })
          }
        />
      </fieldset>

      <fieldset className="form-group">
        <legend className="part-heading">Projects</legend>
        {content.projects.map((one, index) => (
          <div
            key={index}
            className="form-item"
            role="group"
            aria-label={`Project ${index + 1}`}
          >
            <TextField
              label="Project name"
              value={one.name}
              onChange={(name) => project(index, { name })}
            />
            <Area
              label="What it was, one line each"
              rows={3}
              value={one.lines.join("\n")}
              onChange={(text) => project(index, { lines: text.split("\n") })}
            />
            <Button
              variant="plain"
              destructive
              onClick={() =>
                setContent({
                  ...content,
                  projects: content.projects.filter((_, at) => at !== index),
                })
              }
            >
              Remove this project
            </Button>
          </div>
        ))}
        <Button
          variant="secondary"
          onClick={() =>
            setContent({
              ...content,
              projects: [...content.projects, { name: "", lines: [] }],
            })
          }
        >
          Add a project
        </Button>
      </fieldset>

      <div className="form-actions">
        <Button variant="primary" type="submit" disabled={busy}>
          Save
        </Button>
        <Button variant="plain" onClick={onCancel}>
          Cancel
        </Button>
        {cv.edited && (
          <Button
            variant="plain"
            destructive
            onClick={() => void save({ content: null })}
          >
            Go back to my CV as it was read
          </Button>
        )}
      </div>
    </form>
  );
}
