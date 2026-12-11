import { render, screen } from "@testing-library/react";
import { expect, it } from "vitest";
import {
  CvPreview,
  DeletePreview,
  DownloadPreview,
  EXAMPLE_MATCHES,
  MatchesPreview,
  QuestionPreview,
} from "./previews";

it.each([
  ["matches", <MatchesPreview key="m" />, /matches screen: 3 roles/],
  ["a question", <QuestionPreview key="q" />, /where do you want to work/],
  ["a CV being read", <CvPreview key="c" />, /CV being read/],
  ["the data rows", <DownloadPreview key="d" />, /downloads your data/],
  ["deleting an account", <DeletePreview key="x" />, /deleting an account/],
])(
  "draws %s as one picture with a description, out of the product's own parts",
  (_, preview, description) => {
    render(preview);
    const picture = screen.getByRole("img", { name: description });
    // To a person it is a picture: what is inside takes no focus and no click.
    const screenInside = picture.firstElementChild as HTMLElement;
    expect(screenInside.hasAttribute("inert")).toBe(true);
    expect(screenInside.children.length).toBeGreaterThan(0);
    // Always light, whatever stands around it.
    expect(picture.classList.contains("theme-light")).toBe(true);
  },
);

it("shows the matches screen as the product draws it: title, where and pay, the reason", () => {
  render(<MatchesPreview count={2} />);
  const picture = screen.getByRole("img", { name: /2 roles/ });
  const rows = picture.querySelectorAll(".match");
  expect(rows).toHaveLength(2);
  const first = EXAMPLE_MATCHES[0];
  expect(rows[0]?.textContent).toContain(first?.title);
  expect(rows[0]?.textContent).toContain(first?.reason);
  expect(rows[0]?.textContent).toContain("$88,000 to $104,000");
});

it("uses invented people and employers, and never leaves the site", () => {
  for (const match of EXAMPLE_MATCHES) {
    expect(match.id).toMatch(/^example-/);
    expect(match.url).toBe("/sign-up");
  }
  render(<DeletePreview />);
  expect(
    (
      screen.getByLabelText(/Type ada@example\.ca/, {
        selector: "input",
      }) as HTMLInputElement
    ).value,
  ).toBe("ada@example.ca");
});
