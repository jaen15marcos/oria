import { Building2 } from "lucide-react";
import { useEffect, useState } from "react";
import { ApiError, UNREACHABLE, employer } from "../api";
import { Button } from "../components/Button";
import { EmptyState } from "../components/EmptyState";
import { Skeleton } from "../components/Skeleton";
import { navigate } from "../router";
import { Frame } from "./Frame";
import "./Forms.css";

/** `/employer/join/{token}`: a colleague's invitation, accepted with one tap (step 47). */
export function JoinCompany({
  token,
  features,
}: {
  token: string;
  features: string[];
}) {
  const [invite, setInvite] = useState<{ company: string; role: string }>();
  const [gone, setGone] = useState(false);
  const [problem, setProblem] = useState<string>();
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let current = true;
    employer
      .joining(token)
      .then((found) => current && setInvite(found))
      .catch((error: unknown) => {
        if (!current) return;
        if (error instanceof ApiError && error.status === 404) setGone(true);
        else
          setProblem(error instanceof ApiError ? error.message : UNREACHABLE);
      });
    return () => {
      current = false;
    };
  }, [token]);

  async function join() {
    setBusy(true);
    setProblem(undefined);
    try {
      await employer.join(token);
      navigate("/employer");
    } catch (error) {
      setProblem(error instanceof ApiError ? error.message : UNREACHABLE);
      setBusy(false);
    }
  }

  return (
    <Frame title="Join a company" current="/employer" features={features}>
      {problem && (
        <p className="home-problem" role="alert">
          {problem}
        </p>
      )}
      {gone ? (
        <EmptyState
          icon={<Building2 />}
          title="This invitation does not work"
          help="It was used, withdrawn or is more than seven days old. Ask your colleague for a new one."
          action={{
            label: "Go to hiring",
            onClick: () => navigate("/employer"),
          }}
        />
      ) : invite ? (
        <div className="form-group">
          <p className="posting-text">
            A colleague invited you to act for {invite.company} as{" "}
            {invite.role === "admin" ? "an admin" : "a recruiter"}: you will
            write and manage its roles on oria.
          </p>
          <div className="form-actions">
            <Button
              variant="primary"
              disabled={busy}
              onClick={() => void join()}
            >
              Join {invite.company}
            </Button>
          </div>
        </div>
      ) : problem ? null : (
        <Skeleton label="Opening the invitation" rows={2} />
      )}
    </Frame>
  );
}
