import { SearchX } from "lucide-react";
import { useEffect, useState } from "react";
import { ApiError, UNREACHABLE, employer, type PostedJob } from "../api";
import { EmptyState } from "../components/EmptyState";
import { Skeleton } from "../components/Skeleton";
import { navigate } from "../router";
import { Frame } from "./Frame";
import { JobPosting } from "./JobPosting";
import { ReportPosting } from "./ReportPosting";

/** `/jobs/{id}`: a role an employer posted on oria, as a candidate sees it. */
export function JobPage({ id, features }: { id: string; features: string[] }) {
  const [job, setJob] = useState<PostedJob>();
  const [gone, setGone] = useState(false);
  const [problem, setProblem] = useState<string>();

  useEffect(() => {
    let current = true;
    employer
      .job(id)
      .then((loaded) => current && setJob(loaded))
      .catch((error: unknown) => {
        if (!current) return;
        if (error instanceof ApiError && error.status === 404) setGone(true);
        else
          setProblem(error instanceof ApiError ? error.message : UNREACHABLE);
      });
    return () => {
      current = false;
    };
  }, [id]);

  return (
    <Frame
      title={job?.details.title ?? (gone ? "Not open" : "A role")}
      current="/"
      features={features}
    >
      {problem && (
        <p className="home-problem" role="alert">
          {problem}
        </p>
      )}
      {gone ? (
        <EmptyState
          icon={<SearchX />}
          title="This role is no longer open"
          help="The employer has closed or paused it. Your other matches are where you left them."
          action={{ label: "See your matches", onClick: () => navigate("/") }}
        />
      ) : job ? (
        <>
          <JobPosting details={job.details} company={job.company} />
          {/* A role still in draft is its employer's preview: nothing to report yet. */}
          {job.status === "published" && <ReportPosting job={id} />}
        </>
      ) : problem ? null : (
        <Skeleton label="Opening the role" rows={3} />
      )}
    </Frame>
  );
}
