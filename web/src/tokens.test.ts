import { describe, expect, it } from "vitest";
import tokensCss from "./tokens.css?raw";

type Rgba = [number, number, number, number];

function declarations(css: string): Map<string, string> {
  const found = new Map<string, string>();
  for (const match of css.matchAll(/--([\w-]+):\s*([^;]+);/g)) {
    found.set(match[1] as string, (match[2] as string).trim());
  }
  return found;
}

// The first rules hold every token; what follows them only switches the theme, loads the
// font or changes a token at a width. A colour is written once, as light-dark(<light>, <dark>).
const rootEnd = tokensCss.indexOf('\n:root[data-theme="light"]');
const root = declarations(tokensCss.slice(0, rootEnd));
const afterRoot = tokensCss.slice(rootEnd);
const part = "((?:[^(),]|\\([^()]*\\))+)";
const lightDark = new RegExp(`light-dark\\(\\s*${part},\\s*${part}\\)`, "g");
const theme = (index: 1 | 2) =>
  new Map(
    [...root].map(([name, value]) => [
      name,
      value.replace(lightDark, (...found: string[]) =>
        (found[index] as string).trim(),
      ),
    ]),
  );
const light = theme(1);
const dark = theme(2);

function token(theme: Map<string, string>, name: string): string {
  const value = theme.get(name);
  if (value === undefined) throw new Error(`tokens.css has no --${name}`);
  return value;
}

function parseColour(value: string): Rgba {
  const hex = /^#([0-9a-f]{6})$/i.exec(value);
  if (hex) {
    const n = parseInt(hex[1] as string, 16);
    return [n >> 16, (n >> 8) & 255, n & 255, 1];
  }
  const rgba = /^rgba\((\d+), (\d+), (\d+), ([\d.]+)\)$/.exec(value);
  if (!rgba) throw new Error(`not a colour: ${value}`);
  return [Number(rgba[1]), Number(rgba[2]), Number(rgba[3]), Number(rgba[4])];
}

function over(top: Rgba, under: Rgba): Rgba {
  const mix = (i: 0 | 1 | 2) => top[i] * top[3] + under[i] * (1 - top[3]);
  return [mix(0), mix(1), mix(2), 1];
}

function luminance(colour: Rgba): number {
  const channel = (c: number) => {
    const s = c / 255;
    return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return (
    0.2126 * channel(colour[0]) +
    0.7152 * channel(colour[1]) +
    0.0722 * channel(colour[2])
  );
}

/** WCAG contrast of text over a stack of surfaces, the first being opaque. */
function contrast(
  theme: Map<string, string>,
  text: string,
  surfaces: string[],
): number {
  const [base, ...layers] = surfaces.map((name) =>
    parseColour(token(theme, `color-${name}`)),
  );
  if (base === undefined || base[3] !== 1)
    throw new Error("the first surface must be opaque");
  const surface = layers.reduce((under, layer) => over(layer, under), base);
  const a = luminance(
    over(parseColour(token(theme, `color-${text}`)), surface),
  );
  const b = luminance(surface);
  return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
}

describe("tokens.css holds the values of the owner's notes", () => {
  const table: [string, string, string][] = [
    // docs/OWNER_DESIGN_NOTES.md, section 1: black, white and greys; the signal is the inverse.
    ["tint", "#000000", "#FFFFFF"],
    ["tint-fill", "#000000", "#FFFFFF"],
    ["tint-fill-hover", "#333333", "#D9D9D9"],
    ["tint-fill-pressed", "#4D4D4D", "#BFBFBF"],
    ["on-tint", "#FFFFFF", "#000000"],
    ["label", "#000000", "#FFFFFF"],
    ["background", "#FFFFFF", "#000000"],
    ["surface", "#EDEDED", "#191919"],
    ["secondary-text", "#666666", "#8C8C8C"],
    ["separator", "rgba(0,0,0,0.10)", "rgba(255,255,255,0.16)"],
    ["separator-strong", "rgba(0,0,0,0.30)", "rgba(255,255,255,0.30)"],
    // Spec 10.2, untouched by the notes: status, always with a word or an icon.
    ["success", "#34C759", "#30D158"],
    ["warning", "#FF9500", "#FF9F0A"],
    ["destructive", "#FF3B30", "#FF453A"],
  ];
  const spec = (value: string) =>
    parseColour(value.replaceAll(",", ", ").replace(/, 0\./, ", 0."));

  it.each(table)("%s", (name, lightValue, darkValue) => {
    expect(parseColour(token(light, `color-${name}`))).toEqual(
      spec(lightValue),
    );
    expect(parseColour(token(dark, `color-${name}`))).toEqual(spec(darkValue));
  });

  it("one family, served from this origin, with the system's as the fallback", () => {
    expect(token(light, "font-stack").replace(/\s+/g, " ")).toBe(
      '"Schibsted Grotesk", system-ui, -apple-system, "Segoe UI", Roboto, "Helvetica Neue", Arial, sans-serif',
    );
    expect(afterRoot).toContain('font-family: "Schibsted Grotesk";');
    expect(afterRoot).toContain(
      'src: url("./fonts/schibsted-grotesk-latin.woff2") format("woff2");',
    );
    expect(afterRoot).toContain("font-display: swap;");
    expect(tokensCss).not.toMatch(/https?:/);
  });

  // Size / line height in px on a phone, as the notes give them; the file must say them in
  // rem. Headings are weight 500 and set tight; text is 400.
  const type: [string, number, number, number, string][] = [
    ["display", 40, 44, 500, "-0.045em"],
    ["statement", 32, 38.4, 500, "-0.04em"],
    ["section", 28, 33.6, 500, "-0.04em"],
    ["large-title", 32, 38.4, 500, "-0.04em"],
    ["question", 28, 33.6, 500, "-0.04em"],
    ["feature", 22, 26.4, 500, "-0.04em"],
    ["title", 22, 28.6, 500, "-0.03em"],
    ["lead", 18, 23.4, 500, "-0.04em"],
    ["headline", 18, 25.2, 500, "-0.03em"],
    ["body-large", 18, 25.2, 400, "-0.03em"],
    ["body", 16, 24, 400, "-0.025em"],
    ["button", 16, 24, 500, "-0.025em"],
    ["button-large", 18, 24, 500, "-0.022em"],
    ["subheadline", 14, 20, 400, "-0.028em"],
    ["nav", 14, 16, 500, "normal"],
    ["menu", 20, 28, 500, "normal"],
    ["caption", 13, 18, 400, "-0.02em"],
  ];
  const font = (size: number, line: number, weight: number) =>
    `${weight} ${size / 16}rem/${line / 16}rem var(--font-stack)`;
  it.each(type)(
    "type style %s is %d/%d at %d, tracking %s",
    (name, size, line, weight, tracking) => {
      expect(token(light, `font-${name}`)).toBe(font(size, line, weight));
      expect(token(light, `tracking-${name}`)).toBe(tracking);
    },
  );

  it("the table above names every type style, and each has a tracking token", () => {
    const named = (prefix: string) =>
      [...root.keys()]
        .filter((name) => name.startsWith(prefix) && name !== "font-stack")
        .map((name) => name.slice(prefix.length))
        .sort();
    const styles = type.map(([name]) => name).sort();
    expect(named("font-")).toEqual(styles);
    expect(named("tracking-")).toEqual(styles);
  });

  // The headings grow at the two breakpoints: the reference's sizes from 1024 wide.
  const atWidth = (width: number) => {
    const start = afterRoot.indexOf(`@media (min-width: ${width}px) {`);
    expect(start).toBeGreaterThan(-1);
    return declarations(
      afterRoot.slice(start, afterRoot.indexOf("\n}\n", start)),
    );
  };
  it.each([
    [768, "display", 56, 60],
    [768, "statement", 44, 52.8],
    [768, "section", 40, 48],
    [768, "large-title", 40, 48],
    [768, "question", 36, 43.2],
    [768, "feature", 28, 33.6],
    [768, "lead", 22, 28.6],
    [1024, "display", 72, 76],
    [1024, "statement", 52, 62.4],
    [1024, "section", 48, 57.6],
    [1024, "large-title", 48, 57.6],
    [1024, "feature", 32, 38.4],
  ])("from %d wide, %s is %d/%d", (width, name, size, line) => {
    expect(atWidth(width).get(`font-${name}`)).toBe(font(size, line, 500));
  });

  it.each([
    ["focus-ring", "2px"],
    ["focus-offset", "2px"],
    ["radius-pill", "980px"],
    ["radius-media", "24px"],
    ["radius-card", "16px"],
    ["radius-control", "12px"],
    ["button-pad-x", "24px"],
    ["button-large", "48px"],
    ["button-small", "32px"],
    ["target", "44px"],
    ["bar", "64px"],
    ["page", "1280px"],
  ])("shape: %s is %s", (name, value) => {
    expect(token(light, name)).toBe(value);
  });
});

describe("one set of colours, two themes", () => {
  it("follows the system, and data-theme on the root forces light or dark", () => {
    expect(tokensCss.slice(0, rootEnd)).toContain(
      ":root {\n  color-scheme: light dark;\n}",
    );
    expect(afterRoot).toContain(
      ':root[data-theme="light"] {\n  color-scheme: light;\n}',
    );
    expect(afterRoot).toContain(
      ':root[data-theme="dark"] {\n  color-scheme: dark;\n}',
    );
  });

  it("declares every colour on the root and on each part that sets its own theme", () => {
    // So a colour resolves where it stands, with light-dark() or with the build's fallback.
    const start = tokensCss.indexOf(":root,\n.theme-dark,\n.theme-light {\n");
    expect(start).toBeGreaterThan(-1);
    const end = tokensCss.indexOf("\n}\n", start);
    const themed = declarations(tokensCss.slice(start, end));
    const coloured = [...root.keys()].filter(
      (name) => name.startsWith("color-") || name.startsWith("shadow-"),
    );
    expect([...themed.keys()].sort()).toEqual(coloured.sort());
    const elsewhere = (
      tokensCss.slice(0, start) + tokensCss.slice(end)
    ).replace(/\/\*[\s\S]*?\*\//g, "");
    expect(elsewhere).not.toMatch(/#[0-9a-f]{3,8}\b|rgba?\(|light-dark\(/i);
  });

  it("a part of a page can be dark or light whatever the system says", () => {
    expect(afterRoot).toContain(".theme-dark {\n  color-scheme: dark;\n}");
    expect(afterRoot).toContain(".theme-light {\n  color-scheme: light;\n}");
  });

  it("writes each colour once: nothing after the first rule sets a colour", () => {
    expect(tokensCss).not.toContain("prefers-color-scheme");
    expect([...declarations(afterRoot).keys()].sort()).toEqual([
      "action-justify",
      "font-display",
      "font-feature",
      "font-large-title",
      "font-lead",
      "font-question",
      "font-section",
      "font-statement",
      "gutter",
      "hero-overlap",
      "section-gap",
      "section-pad",
      "sheet-form",
      "stage-top",
      "wall-row",
    ]);
    expect(afterRoot).not.toMatch(/#[0-9a-f]{3,8}\b|rgba?\(|light-dark\(/i);
  });

  it("every colour token is a colour in both themes", () => {
    const colours = [...root.keys()].filter((name) =>
      name.startsWith("color-"),
    );
    expect(colours.length).toBeGreaterThan(20);
    for (const name of colours) {
      expect(() => parseColour(token(light, name))).not.toThrow();
      expect(() => parseColour(token(dark, name))).not.toThrow();
    }
    expect(token(light, "color-label")).not.toBe(token(dark, "color-label"));
  });
});

describe("tracking goes with the font", () => {
  const sources = import.meta.glob<string>("./**/*.css", {
    query: "?raw",
    import: "default",
    eager: true,
  });

  function untracked(files: [string, string][]): string[] {
    return files.flatMap(([path, text]) => {
      const lines = text.split("\n").map((line) => line.trim());
      return lines.flatMap((line, index) => {
        const font = /^font: var\(--font-([\w-]+)\);$/.exec(line);
        if (/^font(-size|-family|-weight)?:/.test(line) && !font) {
          return /^font(-weight: var\(--weight-emphasis\)|: inherit);$/.test(
            line,
          )
            ? []
            : [`${path}:${index + 1}: ${line}`];
        }
        if (!font) return [];
        return lines[index + 1] ===
          `letter-spacing: var(--tracking-${font[1]});`
          ? []
          : [`${path}:${index + 1}: ${line}`];
      });
    });
  }

  // A CV is a printed page with its own type (points on a Letter sheet, a serif or a
  // monospace where a format calls for one). Its one style sheet follows paper's rule
  // below instead of the app's.
  const PAPER = "./cv/CvSheet.css";

  it("every rule that sets a type style sets its tracking on the next line", () => {
    const files = Object.entries(sources).filter(
      ([path]) => path !== "./tokens.css" && path !== PAPER,
    );
    expect(files.length).toBeGreaterThan(10);
    expect(files.some(([, text]) => text.includes("font: var(--font-"))).toBe(
      true,
    );
    expect(untracked(files)).toEqual([]);
  });

  it.each([
    ".a {\n  font: var(--font-body);\n  color: inherit;\n}",
    ".a {\n  font: var(--font-body);\n  letter-spacing: var(--tracking-caption);\n}",
    ".a {\n  font: var(--font-body);\n}",
    ".a {\n  font-size: larger;\n}",
    ".a {\n  font: bold 1em serif;\n}",
  ])("reports a seeded rule: %j", (rule) => {
    expect(untracked([["./seeded.css", rule]])).toHaveLength(1);
  });

  /** Lines of a paper style sheet that set type from anything but the paper tokens. */
  function offPaper(text: string): string[] {
    return text
      .split("\n")
      .map((line) => line.trim())
      .filter(
        (line) =>
          (/^font-size:/.test(line) &&
            !/^font-size: (var\(--pt-\d+\)|inherit);$/.test(line)) ||
          (/^font-family:/.test(line) &&
            !/^font-family: var\(--paper-(sans|serif|mono|plain)\);$/.test(
              line,
            )) ||
          (/^line-height:/.test(line) &&
            !/^line-height: var\(--paper-leading(-tight)?\);$/.test(line)) ||
          (/^letter-spacing:/.test(line) &&
            !/^letter-spacing: (var\(--paper-track(-wide|-tight)?\)|normal|inherit);$/.test(
              line,
            )) ||
          /^font:/.test(line) ||
          // Paper has its own five colours: the app's change with the theme.
          (/var\(--color-/.test(line) &&
            !/var\(--color-(paper|ink|ink-soft|paper-line|paper-tint)\)/.test(
              line,
            )) ||
          /var\(--(font|tracking|space)-/.test(line),
      );
  }

  it("paper sets its type and colours from the paper tokens and nothing else", () => {
    const paper = sources[PAPER];
    expect(paper).toContain("font-size: var(--pt-10);");
    expect(offPaper(paper as string)).toEqual([]);
    // And the app never borrows paper's: a point size means nothing off the page.
    const app = Object.entries(sources).filter(
      ([path]) => path !== "./tokens.css" && path !== PAPER,
    );
    expect(
      app.flatMap(([path, text]) =>
        /var\(--(pt-\d+|paper-(sans|serif|mono|plain|leading|track))/.test(text)
          ? [path]
          : [],
      ),
    ).toEqual([]);
  });

  it.each([
    "font-size: var(--space-16);",
    "font-family: Georgia;",
    "font: var(--font-body);",
    "line-height: normal;",
    "letter-spacing: var(--tracking-body);",
    "color: var(--color-label);",
    "margin-top: var(--space-8);",
  ])("paper's rule reports a seeded line: %s", (line) => {
    expect(offPaper(`.cv-x {\n  ${line}\n}`)).toEqual([line]);
  });

  it("accepts a font with its tracking, an inherited font and the emphasis weight", () => {
    expect(
      untracked([
        [
          "./fine.css",
          ".a {\n  font: var(--font-body);\n  letter-spacing: var(--tracking-body);\n  font-weight: var(--weight-emphasis);\n}\n.b {\n  font: inherit;\n}",
        ],
      ]),
    ).toEqual([]);
  });
});

describe("values live in tokens.css and nowhere else", () => {
  const sources = import.meta.glob<string>("./**/*.{css,ts,tsx}", {
    query: "?raw",
    import: "default",
    eager: true,
  });
  const scanned = Object.entries(sources).filter(
    ([path]) => path !== "./tokens.css" && !/\.test\.tsx?$/.test(path),
  );

  const literal =
    /#[0-9a-f]{3,8}\b|\b(?:rgba?|hsla?|oklch|oklab|color-mix|light-dark)\(|\b\d+(?:\.\d+)?(?!fr\b)[a-z]+\b/i;
  // In a style sheet a number with a decimal point is a value too (a scale, a multiplier).
  const decimal = /\d\.\d/;
  const breakpoint = /^@media \((?:min|max)-width: (?:768|1024)px\) \{$/;

  function violations(files: [string, string][]): string[] {
    return files.flatMap(([path, text]) =>
      text
        .split("\n")
        .map((line, index) => ({
          line: line.trim(),
          where: `${path}:${index + 1}`,
        }))
        .filter(
          ({ line }) =>
            !breakpoint.test(line) &&
            (literal.test(line) ||
              (path.endsWith(".css") && decimal.test(line))),
        )
        .map(({ line, where }) => `${where}: ${line}`),
    );
  }

  it("scans the component sources", () => {
    const paths = scanned.map(([path]) => path);
    expect(paths).toContain("./base.css");
    expect(paths).toContain("./components/Button.css");
    expect(paths).toContain("./components/Button.tsx");
    expect(paths).toContain("./Gallery.tsx");
  });

  it("finds no colour or length literal outside tokens.css", () => {
    expect(violations(scanned)).toEqual([]);
  });

  it.each([
    "color: #fff;",
    "background: rgb(0 0 0 / 50%);",
    "color: hsl(210, 100%, 50%);",
    "padding: 12px;",
    "font-size: 1.5rem;",
    "margin: 0 2em;",
    "max-height: 90vh;",
    "max-height: 100dvh;",
    "height: 100svh;",
    "width: 50vmin;",
    "inline-size: 40ch;",
    "rotate: 45deg;",
    "transform: scale(0.96);",
    "max-height: calc(5.5 * var(--target));",
    "transition: opacity 200ms;",
    "color: light-dark(black, white);",
    'style={{ width: "240px" }}',
    "@media (min-width: 600px) {",
  ])("reports a seeded violation: %s", (line) => {
    expect(violations([["./seeded.css", `.a {\n  ${line}\n}`]])).toEqual([
      `./seeded.css:2: ${line}`,
    ]);
  });

  it("allows the two breakpoints, percentages, unitless numbers and token references", () => {
    const fine = [
      "@media (min-width: 768px) {",
      "@media (min-width: 1024px) {",
      "@media (max-width: 768px) {",
      "width: 100%;",
      "flex: 1;",
      "grid-template-columns: 1fr auto 1fr;",
      "padding: var(--space-16);",
      "inset: 0;",
    ];
    expect(violations([["./fine.css", fine.join("\n")]])).toEqual([]);
  });
});

describe("text meets WCAG AA (4.5 to 1) in light and dark", () => {
  // [text token, surfaces from the bottom up] for every pairing the components use.
  const pages = [
    ["background"],
    ["sheet"],
    ["surface"],
    ["inset"],
    ["overlay"],
  ];
  const pairs: [string, string[]][] = [
    ...pages.flatMap((page): [string, string[]][] => [
      ["label", page],
      ["secondary-text", page],
      ["destructive-text", page],
      ["label", [...page, "fill"]], // a track, a skeleton, a row under a finger
    ]),
    ["on-tint", ["tint-fill"]], // primary button, a chosen option, the chosen segment
    ["on-tint", ["tint-fill-hover"]], // primary button under the pointer
    ["on-tint", ["tint-fill-pressed"]], // primary button, pressed
  ];

  describe.each([
    ["light", light],
    ["dark", dark],
  ])("%s", (_, theme) => {
    it.each(pairs)("%s on %j", (text, surfaces) => {
      expect(contrast(theme, text, surfaces)).toBeGreaterThanOrEqual(4.5);
    });
  });

  it("the hero's second line reads on black", () => {
    expect(contrast(dark, "hero-lead", ["background"])).toBeGreaterThanOrEqual(
      4.5,
    );
  });

  it("the check can fail: a warning as text, or a mark's grey, is below AA on white", () => {
    expect(contrast(light, "warning", ["background"])).toBeLessThan(4.5);
    expect(contrast(light, "tertiary-label", ["background"])).toBeLessThan(4.5);
    // The reference's own grey for secondary text, on a raised panel.
    const grey = luminance([115, 115, 115, 1]);
    const panel = luminance(parseColour(token(light, "color-surface")));
    expect((panel + 0.05) / (grey + 0.05)).toBeLessThan(4.5);
  });
});
