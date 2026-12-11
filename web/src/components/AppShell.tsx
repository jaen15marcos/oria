import type { ReactNode } from "react";
import "./AppShell.css";

export type AppShellItem = {
  label: string;
  href: string;
  icon: ReactNode;
  current?: boolean;
};

export type AppShellProps = {
  /** The accessible name of the navigation: "Main". */
  label: string;
  items: AppShellItem[];
  children?: ReactNode;
};

/**
 * One navigation, laid out by width alone: a translucent tab bar fixed to the bottom on phone
 * widths, a sidebar from tablet width. Same items, same order.
 */
export function AppShell({ label, items, children }: AppShellProps) {
  if (items.length < 3 || items.length > 5) {
    throw new Error(`AppShell takes 3 to 5 items, got ${items.length}`);
  }
  return (
    <div className="shell">
      <nav className="shell-nav" aria-label={label}>
        <ul>
          {items.map((item) => (
            <li key={item.href}>
              <a
                href={item.href}
                aria-current={item.current ? "page" : undefined}
              >
                <span className="shell-icon" aria-hidden="true">
                  {item.icon}
                </span>
                {item.label}
              </a>
            </li>
          ))}
        </ul>
      </nav>
      <main className="shell-main">{children}</main>
    </div>
  );
}
