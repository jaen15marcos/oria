import { useEffect, useState } from "react";
import { BRAND } from "../brand";
import { countVisit } from "../channel";
import { ButtonLink } from "../components/Button";
import { SegmentedControl } from "../components/SegmentedControl";
import { Link } from "../router";
import { PostingWall } from "./PostingWall";
import {
  CvPreview,
  DeletePreview,
  DownloadPreview,
  EXAMPLE_MATCHES,
  MatchesPreview,
  QuestionPreview,
} from "./previews";
import { Reveal } from "./Reveal";
import { SiteHeader, type SiteLink } from "./SiteHeader";
import "./Landing.css";

const LINKS: SiteLink[] = [
  { href: "#how", label: "How it works" },
  { href: "#reasons", label: "Reasons" },
  { href: "#data", label: "Your data" },
];

// The three things a person does, in order, each with the screen that does it.
const STEPS = [
  {
    value: "questions",
    label: "Questions",
    title: "One question at a time",
    text: "Ten short questions about the work you want: the roles, a city or remote, the pay, your experience. Most take one tap, and the ten take about two minutes.",
    preview: <QuestionPreview />,
  },
  {
    value: "cv",
    label: "Your CV",
    title: "Your CV becomes the evidence",
    text: "Add a PDF, Word, OpenDocument or text file, or paste the text. It is read once, and each reason you see later points back to it. Leave out anything you wouldn't share with an employer.",
    preview: <CvPreview />,
  },
  {
    value: "matches",
    label: "Matches",
    title: "Roles that fit, every day",
    text: "Postings are read every few hours, and your agent looks through them again each day while you use the app. You see the roles that fit, each with one sentence on why.",
    preview: <MatchesPreview count={2} />,
  },
] as const;

type Step = (typeof STEPS)[number]["value"];

const FEATURED = EXAMPLE_MATCHES[0] as (typeof EXAMPLE_MATCHES)[number];

/**
 * The first page, for someone who is not signed in: what the product does, shown with its
 * own screens, and the way in (docs/OWNER_DESIGN_NOTES.md, section 6).
 */
export function Landing() {
  const [step, setStep] = useState<Step>("questions");
  const shown = STEPS.find((entry) => entry.value === step) ?? STEPS[0];

  // A link to a part of this page (`/#data`) arrives before the page is drawn, so the
  // browser finds nothing to scroll to: go there once the parts exist.
  // One visit counted for the owner's funnel (spec 13): a number, nothing about the visitor.
  useEffect(countVisit, []);

  useEffect(() => {
    const part = window.location.hash.slice(1);
    if (part) document.getElementById(part)?.scrollIntoView();
  }, []);

  return (
    <div className="site">
      <title>{`${BRAND}: the roles that fit you, and why`}</title>
      <SiteHeader links={LINKS} />
      <div data-site-page>
        <main>
          <section className="hero theme-dark" data-site-theme="dark">
            <PostingWall />
            <div className="hero-copy">
              <h1 className="hero-title">
                <span>The world is</span> <span>for the brave.</span>
              </h1>
              <p className="hero-lead">
                The roles that fit you, found every day, each with the reason it
                fits.
              </p>
              <ButtonLink variant="primary" size="large" to="/sign-up">
                Create your account
              </ButtonLink>
            </div>
          </section>

          <section className="band theme-light" data-site-theme="light">
            <div className="hero-preview">
              <MatchesPreview />
            </div>
            <div className="page statement">
              <Reveal>
                <p className="statement-text">
                  Every posting gets read, so you only read the ones that fit.
                </p>
              </Reveal>
              <Reveal order={1}>
                <p className="statement-note">
                  Roles in Canada, read from employers&rsquo; own career pages.
                  The beta covers tech, finance and accounting.
                </p>
              </Reveal>
            </div>

            <div className="page part" id="how">
              <Reveal>
                <div className="part-header">
                  <h2 className="part-title">
                    <span>Ten questions.</span>{" "}
                    <span>Then your agent goes to work.</span>
                  </h2>
                  <p className="part-lead">
                    Answer once and add your CV. From then on the looking is
                    done for you.
                  </p>
                </div>
              </Reveal>
              <Reveal>
                <div className="demo">
                  <SegmentedControl
                    label="The three steps"
                    options={STEPS.map(({ value, label }) => ({
                      value,
                      label,
                    }))}
                    value={step}
                    onChange={setStep}
                  />
                  <div className="stage theme-dark">
                    <div className="stage-screen" key={shown.value}>
                      {shown.preview}
                    </div>
                  </div>
                  <div className="caption" aria-live="polite">
                    <h3 className="caption-title">{shown.title}</h3>
                    <p className="caption-text">{shown.text}</p>
                  </div>
                </div>
              </Reveal>
            </div>
          </section>

          <section
            className="band theme-dark"
            data-site-theme="dark"
            id="reasons"
          >
            <div className="page part">
              <Reveal>
                <div className="part-header">
                  <h2 className="part-title">
                    Every match comes with a reason.
                  </h2>
                  <p className="part-lead">
                    Never a score. One sentence that says why the role fits,
                    written from what is in your CV.
                  </p>
                </div>
              </Reveal>
              <Reveal>
                <figure className="reason">
                  <blockquote className="reason-text">
                    {FEATURED.reason}
                  </blockquote>
                  <figcaption className="reason-role">
                    <span>{FEATURED.title}</span>
                    <span>
                      {FEATURED.employer}, {FEATURED.location}
                    </span>
                    <span>An example, not a real posting.</span>
                  </figcaption>
                </figure>
              </Reveal>
              <div className="pair">
                <Reveal>
                  <article className="point">
                    <h3 className="caption-title">Read at the source</h3>
                    <p className="caption-text">
                      Postings come from the employer&rsquo;s own career page,
                      and every match opens the original. A role that closes
                      there leaves your list.
                    </p>
                  </article>
                </Reveal>
                <Reveal order={1}>
                  <article className="point">
                    <h3 className="caption-title">Your answers decide</h3>
                    <p className="caption-text">
                      The roles you chose, your city or remote, your pay and
                      your level are applied before anything is shown. Change
                      one in the settings and the list follows.
                    </p>
                  </article>
                </Reveal>
              </div>
            </div>
          </section>

          <section
            className="band theme-light"
            data-site-theme="light"
            id="data"
          >
            <div className="page part">
              <Reveal>
                <div className="part-header">
                  <h2 className="part-title">What you give stays yours.</h2>
                  <p className="part-lead">
                    Take a copy of everything held about you, or delete your
                    account, from the settings. Both take a minute.
                  </p>
                </div>
              </Reveal>
              <div className="pair">
                <Reveal>
                  <article className="card">
                    <div className="card-frame">
                      <DownloadPreview />
                    </div>
                    <h3 className="caption-title">Download everything</h3>
                    <p className="caption-text">
                      One file with your answers, your CV and your matches.
                      Email is one switch, on the same screen.
                    </p>
                  </article>
                </Reveal>
                <Reveal order={1}>
                  <article className="card">
                    <div className="card-frame">
                      <DeletePreview />
                    </div>
                    <h3 className="caption-title">Delete it all</h3>
                    <p className="caption-text">
                      Type your email address to confirm. Your account, your CV
                      and your matches are removed.
                    </p>
                  </article>
                </Reveal>
              </div>
            </div>
          </section>

          <section className="band closing theme-dark" data-site-theme="dark">
            <div className="page">
              <Reveal>
                <p className="statement-text">
                  Either you believe in yourself and do it, or there is no
                  progress.
                </p>
              </Reveal>
              <Reveal order={1}>
                <ButtonLink variant="primary" size="large" to="/sign-up">
                  Create your account
                </ButtonLink>
              </Reveal>
            </div>
          </section>
        </main>

        <footer className="footer theme-light" data-site-theme="light">
          <div className="page footer-grid">
            <p className="footer-brand">{BRAND}</p>
            <nav className="footer-links" aria-label="This page">
              <h2>This page</h2>
              {LINKS.map((link) => (
                <a key={link.href} href={link.href}>
                  {link.label}
                </a>
              ))}
            </nav>
            <nav className="footer-links" aria-label="Your account">
              <h2>Your account</h2>
              <Link to="/sign-up">Create your account</Link>
              <Link to="/sign-in">Sign in</Link>
            </nav>
            <p className="footer-legal">
              &copy; {new Date().getFullYear()} {BRAND}. A beta, in Canada.
            </p>
          </div>
        </footer>
      </div>
    </div>
  );
}
