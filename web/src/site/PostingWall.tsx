import { useEffect, useRef } from "react";
import "./PostingWall.css";

// Role titles of the kinds the beta supports (spec 2): tech, finance and accounting.
const TITLES = [
  "Data Analyst",
  "Staff Accountant",
  "Software Developer",
  "Financial Analyst",
  "Product Manager",
  "Senior Auditor",
  "Machine Learning Engineer",
  "Controller",
  "DevOps Engineer",
  "Payroll Specialist",
  "Data Engineer",
  "Treasury Analyst",
  "Front-End Developer",
  "Tax Associate",
  "Risk Analyst",
  "Quality Assurance Engineer",
  "Accounts Payable Clerk",
  "Security Analyst",
  "Investment Analyst",
  "Site Reliability Engineer",
  "Bookkeeper",
  "Business Analyst",
  "Credit Analyst",
  "Mobile Developer",
  "Compliance Officer",
  "Cloud Architect",
  "Underwriter",
  "Actuarial Analyst",
  "Engineering Manager",
  "Cost Accountant",
  "Data Scientist",
  "Internal Auditor",
  "Back-End Developer",
  "Portfolio Analyst",
  "Solutions Architect",
  "Financial Controller",
  "Database Administrator",
  "Budget Analyst",
  "Platform Engineer",
  "Accounts Receivable Specialist",
] as const;

const ROWS = 18;
const PER_ROW = 9;
// Rows start at different places in the list, so no two neighbours read the same.
const STRIDE = 7;
// One title in three fits, each lit at its own moment; which three differs by row. A row
// is several windows wide, so a few of them are in view at any time.
const FITS_EVERY = 3;

function rowTitles(row: number): string[] {
  return Array.from(
    { length: PER_ROW },
    (_, n) => TITLES[(row * STRIDE + n) % TITLES.length] as string,
  );
}

/**
 * The backdrop of the hero: every posting read, most of them passed over, a few that fit lit
 * for a moment. Rows drift slowly, each the other way from its neighbour. It is decoration:
 * hidden from assistive technology, still when the hero is out of view, and static (with the
 * same few titles lit) for people who ask for less motion.
 */
export function PostingWall() {
  const wall = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const element = wall.current;
    if (!element) return;
    const observer = new IntersectionObserver((entries) => {
      for (const entry of entries)
        element.dataset.paused = String(!entry.isIntersecting);
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  return (
    <div ref={wall} className="wall" aria-hidden="true">
      {Array.from({ length: ROWS }, (_, row) => {
        const titles = rowTitles(row);
        return (
          <div key={row} className="wall-row" style={{ "--row": row }}>
            {/* Twice, so the row can turn without a seam. */}
            {[0, 1].map((copy) => (
              <div key={copy} className="wall-strip">
                {titles.map((title, n) => (
                  // The words are drawn by the style sheet from the attribute: they are a
                  // texture, not text to find, select or measure for contrast.
                  <span
                    key={n}
                    data-title={title}
                    data-lit={n % FITS_EVERY === row % FITS_EVERY || undefined}
                    style={{ "--n": n }}
                  />
                ))}
              </div>
            ))}
          </div>
        );
      })}
    </div>
  );
}
