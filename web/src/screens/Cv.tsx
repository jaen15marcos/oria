import { FileText } from "lucide-react";
import { useEffect, useState } from "react";
import {
  ApiError,
  UNREACHABLE,
  ownCv,
  type Cv as CvRecord,
  type CvContact,
  type CvContent,
} from "../api";
import { Button } from "../components/Button";
import { EmptyState } from "../components/EmptyState";
import { Skeleton } from "../components/Skeleton";
import { useToast } from "../components/Toast";
import { CvSheet } from "../cv/CvSheet";
import { FORMATS, format as formatOf } from "../cv/formats";
import { navigate } from "../router";
import { CvEditor } from "./CvEditor";
import { Frame } from "./Frame";
import "./Cv.css";
import "./Forms.css";

type Change = {
  format?: string;
  contact?: CvContact;
  content?: CvContent | null;
};

/**
 * The person's CV in eight formats. Each small page in the gallery is their own CV drawn in
 * that format, not a sample; choosing one shows it large, ready to edit or to print as a
 * PDF. The words are the ones read off the CV they added until they edit them: a format
 * changes how a CV looks and never what it says.
 */
export function Cv({ features }: { features: string[] }) {
  const [cv, setCv] = useState<CvRecord>();
  // Nothing to show yet: no CV ("needed"), or one that has not been read yet ("waiting").
  const [missing, setMissing] = useState<"needed" | "waiting">();
  const [attempt, setAttempt] = useState(0);
  const [problem, setProblem] = useState<string>();
  const [editing, setEditing] = useState(false);
  const toast = useToast();

  useEffect(() => {
    let current = true;
    ownCv
      .get()
      .then((loaded) => current && setCv(loaded))
      .catch((error: unknown) => {
        if (!current) return;
        if (error instanceof ApiError && error.code === "cv_needed")
          setMissing("needed");
        else if (error instanceof ApiError && error.code === "cv_waiting")
          setMissing("waiting");
        else
          setProblem(error instanceof ApiError ? error.message : UNREACHABLE);
      });
    return () => {
      current = false;
    };
  }, [attempt]);

  async function keep(change: Change): Promise<boolean> {
    setProblem(undefined);
    try {
      setCv(await ownCv.save(change));
      return true;
    } catch (error) {
      setProblem(error instanceof ApiError ? error.message : UNREACHABLE);
      return false;
    }
  }

  const chosen = formatOf(cv?.format ?? "");
  return (
    <Frame title="Your CV" current="/cv" features={features}>
      {problem && (
        <p className="home-problem" role="alert">
          {problem}
        </p>
      )}
      {missing === "waiting" ? (
        <EmptyState
          icon={<FileText />}
          title="Your CV is waiting to be read"
          help="As soon as it has been read, it appears here in eight formats. There is nothing you need to do."
          action={{
            label: "Look again",
            onClick: () => {
              setMissing(undefined);
              setAttempt(attempt + 1);
            },
          }}
        />
      ) : missing === "needed" ? (
        <EmptyState
          icon={<FileText />}
          title="Add your CV to see it in eight formats"
          help="Upload the CV you have, or paste its text. Every format is made from what it says, word for word."
          action={{
            label: "Add your CV",
            onClick: () => navigate("/settings/answers/10"),
          }}
        />
      ) : cv === undefined ? (
        problem ? null : (
          <Skeleton label="Setting your CV" rows={3} />
        )
      ) : editing ? (
        <CvEditor
          cv={cv}
          onCancel={() => setEditing(false)}
          onSave={async (change) => {
            if (await keep(change)) {
              setEditing(false);
              toast({ message: "Saved. Every format shows the change." });
            }
          }}
        />
      ) : (
        <div className="cv-screen">
          <p className="lead-text">
            One CV, eight ways to set it. The words are yours, as they were read
            from the CV you added. A format changes how they look, never what
            they say.
          </p>
          <section className="cv-formats" aria-labelledby="cv-formats">
            <h2 id="cv-formats" className="part-heading">
              Choose a format
            </h2>
            <ul className="cv-gallery">
              {FORMATS.map((one) => (
                <li key={one.key} className="cv-choice">
                  {/* The person's own CV in this format, as a picture of the page. */}
                  <div className="cv-thumb" aria-hidden="true" inert>
                    <CvSheet
                      content={cv.content}
                      contact={cv.contact}
                      format={one.key}
                    />
                  </div>
                  <button
                    type="button"
                    className="cv-choice-name"
                    aria-pressed={cv.format === one.key}
                    onClick={() => void keep({ format: one.key })}
                  >
                    {one.name}
                  </button>
                </li>
              ))}
            </ul>
          </section>
          <section className="cv-chosen" aria-labelledby="cv-chosen">
            <div className="cv-chosen-head">
              <h2 id="cv-chosen" className="part-heading">
                {chosen.name}
              </h2>
              <p className="note-text">
                {chosen.note}
                {chosen.oneColumn
                  ? ""
                  : " Its columns are best sent to a person: for a form that reads a CV by machine, choose Plain."}
              </p>
              {cv.contact.name === "" && (
                <p className="note-text">
                  Your name and phone number are not kept when a CV is read. Add
                  them under Edit, once, for every format.
                </p>
              )}
              <div className="form-actions">
                <Button variant="primary" onClick={() => window.print()}>
                  Download PDF
                </Button>
                <Button variant="secondary" onClick={() => setEditing(true)}>
                  Edit
                </Button>
              </div>
              <p className="note-text">
                Download PDF opens your browser&apos;s print window: choose
                &quot;Save as PDF&quot; there. The page is US Letter.
              </p>
            </div>
            <div className="cv-preview">
              <CvSheet
                content={cv.content}
                contact={cv.contact}
                format={cv.format}
              />
            </div>
          </section>
        </div>
      )}
    </Frame>
  );
}
