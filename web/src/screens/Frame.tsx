import { Settings as SettingsIcon } from "lucide-react";
import type { ReactNode } from "react";
import { NavigationBar } from "../components/NavigationBar";
import { BRAND } from "../brand";
import { Link } from "../router";
import "./Frame.css";

/** The signed-in screens a person moves between, in the order they are shown. */
function destinations(features: string[]) {
  return [
    { to: "/", label: "Matches" },
    { to: "/cv", label: "Your CV" },
    ...(features.includes("applications")
      ? [{ to: "/applications", label: "Applications" }]
      : []),
    { to: "/employer", label: "Hiring" },
  ];
}

/**
 * The frame every main signed-in screen shares: the bar with the product's name and the way
 * to the settings, the screen's title, and one line of navigation between the screens. A
 * feature that is switched off is not offered.
 */
export function Frame({
  title,
  current,
  features,
  children,
}: {
  title: string;
  /** The path of this screen, marked as the current page in the navigation. */
  current: string;
  features: string[];
  children: ReactNode;
}) {
  return (
    <main className="home">
      <title>{title}</title>
      <NavigationBar
        title={title}
        leading={<span className="home-brand">{BRAND}</span>}
        action={
          <Link to="/settings" aria-label="Settings">
            <SettingsIcon aria-hidden="true" />
          </Link>
        }
      />
      <nav className="main-nav" aria-label="Main">
        {destinations(features).map((item) => (
          <Link
            key={item.to}
            to={item.to}
            aria-current={item.to === current ? "page" : undefined}
          >
            {item.label}
          </Link>
        ))}
      </nav>
      <div className="home-column">{children}</div>
    </main>
  );
}
