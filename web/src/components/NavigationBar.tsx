import { useEffect, useRef, useState, type ReactNode } from "react";
import "./NavigationBar.css";

export type NavigationBarProps = {
  title: string;
  /** One trailing action at most. */
  action?: ReactNode;
};

/**
 * The large title sits in the content as the page's h1. When it scrolls out of view the bar
 * collapses: it turns translucent and shows the title as a centred headline.
 */
export function NavigationBar({ title, action }: NavigationBarProps) {
  const large = useRef<HTMLHeadingElement>(null);
  const [collapsed, setCollapsed] = useState(false);

  useEffect(() => {
    const observer = new IntersectionObserver((entries) => {
      const last = entries.at(-1);
      if (last) setCollapsed(!last.isIntersecting);
    });
    if (large.current) observer.observe(large.current);
    return () => observer.disconnect();
  }, []);

  return (
    <>
      <header className="navbar" data-collapsed={collapsed}>
        <span className="navbar-title" aria-hidden="true">
          {title}
        </span>
        {action !== undefined && <div className="navbar-action">{action}</div>}
      </header>
      <h1 ref={large} className="navbar-large-title">
        {title}
      </h1>
    </>
  );
}
