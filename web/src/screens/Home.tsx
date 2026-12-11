import { Search } from "lucide-react";
import { useEffect, useState } from "react";
import {
  ApiError,
  UNREACHABLE,
  applications as applicationsApi,
  matches as matchesApi,
  type Mark,
  type Matches,
} from "../api";
import { EmptyState } from "../components/EmptyState";
import { Skeleton } from "../components/Skeleton";
import { useToast } from "../components/Toast";
import { navigate } from "../router";
import { Frame } from "./Frame";
import { MatchList } from "./MatchList";
import "./Matches.css";

/** The signed-in home: the roles that fit, each with its reason. Nothing else. */
export function Home({ features = [] }: { features?: string[] }) {
  const [found, setFound] = useState<Matches>();
  const [problem, setProblem] = useState<string>();
  const toast = useToast();

  /** Keeps a role, turns it down, or takes either back. A role turned down can be undone. */
  async function mark(id: string, to: Mark) {
    setProblem(undefined);
    try {
      setFound(await matchesApi.mark(id, to));
      if (to === "dismissed") {
        toast({
          message: "Removed. It won't be shown again.",
          action: { label: "Undo", onClick: () => void mark(id, "none") },
        });
      }
    } catch (error) {
      setProblem(error instanceof ApiError ? error.message : UNREACHABLE);
    }
  }

  /** The person says they applied for a role: it goes to their applications as "Applied". */
  async function applied(id: string) {
    setProblem(undefined);
    try {
      await applicationsApi.setStage(id, "sent");
      setFound(
        (now) =>
          now && {
            ...now,
            matches: now.matches.map((match) =>
              match.id === id ? { ...match, applied: true } : match,
            ),
          },
      );
      toast({
        message: "Kept in your applications as applied.",
        action: { label: "See them", onClick: () => navigate("/applications") },
      });
    } catch (error) {
      setProblem(error instanceof ApiError ? error.message : UNREACHABLE);
    }
  }

  async function look() {
    setProblem(undefined);
    try {
      setFound(await matchesApi.refresh());
    } catch (error) {
      setProblem(error instanceof ApiError ? error.message : UNREACHABLE);
    }
  }

  useEffect(() => {
    let current = true;
    matchesApi
      .refresh()
      .then((next) => current && setFound(next))
      .catch((error: unknown) => {
        if (!current) return;
        setProblem(error instanceof ApiError ? error.message : UNREACHABLE);
        setFound({ matches: [], ran_at: null });
      });
    return () => {
      current = false;
    };
  }, []);

  return (
    <Frame title="Your matches" current="/" features={features}>
      {problem && (
        <p className="home-problem" role="alert">
          {problem}
        </p>
      )}
      {found === undefined ? (
        <Skeleton label="Looking for roles that fit" rows={3} />
      ) : found.matches.length === 0 ? (
        <EmptyState
          icon={<Search />}
          title="No roles fit yet"
          help="Your agent looks every day. New postings arrive every few hours."
          action={{ label: "Look again", onClick: () => void look() }}
        />
      ) : (
        <>
          <MatchList
            matches={found.matches}
            label="Roles that fit you"
            onMark={(id, to) => void mark(id, to)}
            onApplied={
              features.includes("applications")
                ? (id) => void applied(id)
                : undefined
            }
            prepare={features.includes("tailoring")}
          />
          <p className="home-note">Your agent looks again every day.</p>
        </>
      )}
    </Frame>
  );
}
