import { Search } from "lucide-react";
import { useEffect, useState } from "react";
import {
  ApiError,
  UNREACHABLE,
  applications as applicationsApi,
  matches as matchesApi,
  today as todayApi,
  type Mark,
  type Matches,
  type TodayItem,
} from "../api";
import { EmptyState } from "../components/EmptyState";
import { Skeleton } from "../components/Skeleton";
import { useToast } from "../components/Toast";
import { Link, navigate } from "../router";
import { Frame } from "./Frame";
import { MatchList } from "./MatchList";
import "./Matches.css";

/**
 * The signed-in home: what waits on the person, if anything, then the roles that fit, each
 * with its reason.
 */
export function Home({ features = [] }: { features?: string[] }) {
  const [found, setFound] = useState<Matches>();
  const [problem, setProblem] = useState<string>();
  const [needs, setNeeds] = useState<TodayItem[]>([]);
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

  // What waits on the person, apart from the roles this screen lists. A help, not the screen:
  // if it cannot be had, the matches are shown without it.
  useEffect(() => {
    let current = true;
    todayApi
      .get()
      .then(
        (loaded) =>
          current &&
          setNeeds(loaded.items.filter((item) => item.kind !== "look")),
      )
      .catch(() => undefined);
    return () => {
      current = false;
    };
  }, []);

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
      {needs.length > 0 && (
        <section className="today" aria-labelledby="today-title">
          <h2 id="today-title" className="today-title">
            What needs you
          </h2>
          <ul className="today-list">
            {needs.map((item) => (
              <li key={`${item.kind}-${item.href}-${item.text}`}>
                <Link to={item.href}>{item.text}</Link>
              </li>
            ))}
          </ul>
        </section>
      )}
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
