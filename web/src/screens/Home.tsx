import { Search, Settings as SettingsIcon } from "lucide-react";
import { useEffect, useState } from "react";
import {
  ApiError,
  UNREACHABLE,
  matches as matchesApi,
  type Matches,
} from "../api";
import { EmptyState } from "../components/EmptyState";
import { NavigationBar } from "../components/NavigationBar";
import { Skeleton } from "../components/Skeleton";
import { BRAND } from "../brand";
import { Link } from "../router";
import { MatchList } from "./MatchList";
import "./Matches.css";

/** The signed-in home: the roles that fit, each with its reason. Nothing else. */
export function Home() {
  const [found, setFound] = useState<Matches>();
  const [problem, setProblem] = useState<string>();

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
    <main className="home">
      <title>Your matches</title>
      <NavigationBar
        title="Your matches"
        leading={<span className="home-brand">{BRAND}</span>}
        action={
          <Link to="/settings" aria-label="Settings">
            <SettingsIcon aria-hidden="true" />
          </Link>
        }
      />
      <div className="home-column">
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
            <MatchList matches={found.matches} label="Roles that fit you" />
            <p className="home-note">Your agent looks again every day.</p>
          </>
        )}
      </div>
    </main>
  );
}
