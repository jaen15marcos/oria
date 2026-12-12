import { useId, useState } from "react";
import {
  ApiError,
  REPORT_REASONS,
  UNREACHABLE,
  reports,
  type ReportReason,
} from "../api";
import { Button } from "../components/Button";
import { Sheet } from "../components/Sheet";
import "../components/QuestionCard.css";
import "./Forms.css";

/**
 * "Report this posting" (spec 4 and 12): the person says what is wrong, and oria looks at
 * it. Nothing is sent to the employer and nothing is taken down by itself, so the words
 * promise neither.
 */
export function ReportPosting({ job }: { job: string }) {
  const [open, setOpen] = useState(false);
  const [reason, setReason] = useState<ReportReason>();
  const [details, setDetails] = useState("");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string>();
  const [sent, setSent] = useState(false);
  const heading = useId();
  const area = useId();

  async function send() {
    if (!reason || busy) return;
    setBusy(true);
    setProblem(undefined);
    try {
      await reports.send(job, reason, details);
      setSent(true);
    } catch (error: unknown) {
      setProblem(error instanceof ApiError ? error.message : UNREACHABLE);
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      {/* Under the posting, at its left edge like the rest of it. */}
      <div className="form-actions">
        <Button variant="plain" onClick={() => setOpen(true)}>
          Report this posting
        </Button>
      </div>
      <Sheet open={open} onOpenChange={setOpen} title="Report this posting">
        {sent ? (
          <div className="form-group">
            <p className="posting-text" role="status">
              Thank you. Someone at oria reads every report. The employer is not
              told who sent it.
            </p>
            <Button variant="primary" onClick={() => setOpen(false)}>
              Done
            </Button>
          </div>
        ) : (
          <form
            className="form-group"
            onSubmit={(event) => {
              event.preventDefault();
              void send();
            }}
          >
            <p className="part-heading" id={heading}>
              What is wrong with it?
            </p>
            <div
              className="question-options"
              role="radiogroup"
              aria-labelledby={heading}
            >
              {(Object.entries(REPORT_REASONS) as [ReportReason, string][]).map(
                ([key, words]) => (
                  <label key={key} className="question-option">
                    <input
                      type="radio"
                      name="reason"
                      value={key}
                      checked={reason === key}
                      onChange={() => setReason(key)}
                    />
                    {words}
                  </label>
                ),
              )}
            </div>
            <div className="field">
              <label className="field-label" htmlFor={area}>
                Anything we should know (optional)
              </label>
              <textarea
                id={area}
                className="field-input form-area"
                rows={3}
                maxLength={1000}
                value={details}
                onChange={(event) => setDetails(event.target.value)}
              />
            </div>
            {problem && (
              <p className="home-problem" role="alert">
                {problem}
              </p>
            )}
            <Button
              variant="primary"
              type="submit"
              disabled={reason === undefined || busy}
            >
              {busy ? "Sending…" : "Send report"}
            </Button>
          </form>
        )}
      </Sheet>
    </>
  );
}
