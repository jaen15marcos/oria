import { lazy, Suspense, useEffect, useState } from "react";
import { account, type User } from "./api";
import { navigate, usePath } from "./router";
import { Auth } from "./screens/Auth";
import { Home } from "./screens/Home";

// The component gallery is for building and design review, not for users: loaded only on /gallery.
const Gallery = lazy(() =>
  import("./Gallery").then((module) => ({ default: module.Gallery })),
);

/** Who is signed in: unknown until `GET /api/v1/me` answers, then a user or nobody. */
type Session = { state: "checking" } | { state: "known"; user?: User };

export function App() {
  const path = usePath();
  const [session, setSession] = useState<Session>({ state: "checking" });

  useEffect(() => {
    let current = true;
    account
      .me()
      .then((user) => current && setSession({ state: "known", user }))
      // 401 means nobody; any other failure also shows the sign-in screen, which says
      // what went wrong when the person tries.
      .catch(() => current && setSession({ state: "known" }));
    return () => {
      current = false;
    };
  }, []);

  const authScreen = path === "/sign-in" || path === "/sign-up";
  const user = session.state === "known" ? session.user : undefined;
  const target =
    path === "/gallery" || session.state === "checking"
      ? undefined
      : user && authScreen
        ? "/"
        : !user && !authScreen
          ? "/sign-in"
          : undefined;

  useEffect(() => {
    if (target) navigate(target, { replace: true });
  }, [target]);

  if (path === "/gallery") {
    return (
      <Suspense fallback={<main aria-busy="true" />}>
        <Gallery />
      </Suspense>
    );
  }
  if (session.state === "checking" || target) {
    return <main aria-busy="true" />;
  }
  if (user) {
    return (
      <Home user={user} onSignedOut={() => setSession({ state: "known" })} />
    );
  }
  return (
    <Auth
      key={path}
      mode={path === "/sign-up" ? "sign-up" : "sign-in"}
      onSignedIn={(signedIn) => setSession({ state: "known", user: signedIn })}
    />
  );
}
