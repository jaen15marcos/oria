import { useEffect, useId, useRef, useState } from "react";
import { BRAND } from "../brand";
import { ButtonLink } from "../components/Button";
import { Link } from "../router";
import "./SiteHeader.css";

export type SiteLink = { href: string; label: string };

/**
 * Which part of the page is under the bar: its theme becomes the bar's, so the bar is white
 * on the dark parts and black on the light ones. Parts say theirs with `data-site-theme`.
 */
function useThemeUnderBar(): "dark" | "light" {
  const [theme, setTheme] = useState<"dark" | "light">("dark");
  useEffect(() => {
    const parts = document.querySelectorAll<HTMLElement>("[data-site-theme]");
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          const part = entry.target as HTMLElement;
          if (entry.isIntersecting)
            setTheme(part.dataset.siteTheme === "light" ? "light" : "dark");
        }
      },
      // A line just under the top of the window: the part that crosses it is under the bar.
      { rootMargin: "-4% 0% -96% 0%" },
    );
    parts.forEach((part) => observer.observe(part));
    return () => observer.disconnect();
  }, []);
  return theme;
}

/** Whether the page has scrolled away from its top: the bar is then solid, with a hairline. */
function useScrolled(): boolean {
  const [scrolled, setScrolled] = useState(false);
  useEffect(() => {
    const update = () => setScrolled(window.scrollY > 0);
    update();
    window.addEventListener("scroll", update, { passive: true });
    return () => window.removeEventListener("scroll", update);
  }, []);
  return scrolled;
}

/**
 * The bar of the site: the name, the parts of the page and the way in. On a phone the parts
 * move into a menu that covers the screen; while it is open the page behind it is inert, so
 * Tab stays in the menu, and Escape closes it.
 */
export function SiteHeader({ links }: { links: SiteLink[] }) {
  const under = useThemeUnderBar();
  const scrolled = useScrolled();
  const [open, setOpen] = useState(false);
  const menu = useId();
  const toggle = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!open) return;
    const page = document.querySelector<HTMLElement>("[data-site-page]");
    page?.setAttribute("inert", "");
    document.documentElement.dataset.locked = "true";
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      setOpen(false);
      toggle.current?.focus();
    };
    // The menu is for a phone: in a window made wide again the style sheet hides its
    // button and shows the links in the bar, so the menu closes.
    const onResize = () => {
      if (toggle.current && getComputedStyle(toggle.current).display === "none")
        setOpen(false);
    };
    document.addEventListener("keydown", onKey);
    window.addEventListener("resize", onResize);
    return () => {
      page?.removeAttribute("inert");
      delete document.documentElement.dataset.locked;
      document.removeEventListener("keydown", onKey);
      window.removeEventListener("resize", onResize);
    };
  }, [open]);

  return (
    <header
      className={`site-header ${open || under === "dark" ? "theme-dark" : "theme-light"}`}
      data-solid={scrolled || open}
      data-open={open}
    >
      <div className="site-bar">
        <Link className="site-brand" to="/" aria-label={`${BRAND}, first page`}>
          {BRAND}
        </Link>
        <nav className="site-links" aria-label="Parts of this page">
          {links.map((link) => (
            <a key={link.href} href={link.href}>
              {link.label}
            </a>
          ))}
        </nav>
        <ButtonLink variant="primary" size="small" to="/sign-in">
          Sign in
        </ButtonLink>
        <button
          ref={toggle}
          type="button"
          className="site-toggle"
          aria-expanded={open}
          aria-controls={menu}
          aria-label={open ? "Close the menu" : "Open the menu"}
          onClick={() => setOpen(!open)}
        >
          <span aria-hidden="true" />
          <span aria-hidden="true" />
        </button>
      </div>
      <div className="site-menu" id={menu} hidden={!open}>
        <nav aria-label="Parts of this page">
          {links.map((link, n) => (
            <a
              key={link.href}
              href={link.href}
              style={{ "--order": n }}
              onClick={() => setOpen(false)}
            >
              {link.label}
            </a>
          ))}
        </nav>
        <ButtonLink variant="primary" size="large" to="/sign-up">
          Create your account
        </ButtonLink>
      </div>
    </header>
  );
}
