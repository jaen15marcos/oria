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

// The first rule holds every token; what follows it only switches the theme or changes a
// token at a width. A colour is written once there, as light-dark(<light>, <dark>).
const rootEnd = tokensCss.indexOf("\n}\n");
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

describe("tokens.css holds the values of spec 10.2 as the owner's notes changed them", () => {
  const table: [string, string, string][] = [
    // docs/OWNER_DESIGN_NOTES.md, sections 1 and 6.
    ["tint", "#0071E3", "#0071E3"],
    ["tint-fill", "#0071E3", "#0071E3"],
    ["tint-fill-hover", "#0076DF", "#0076DF"],
    ["tint-fill-pressed", "#006EDB", "#006EDB"],
    ["tint-text", "#0066CC", "#2997FF"],
    ["label", "#1D1D1F", "#F5F5F7"],
    ["secondary-label", "rgba(60,60,67,0.60)", "rgba(235,235,245,0.60)"],
    ["tertiary-label", "rgba(60,60,67,0.30)", "rgba(235,235,245,0.30)"],
    ["background", "#FFFFFF", "#000000"],
    ["grouped-background", "#F5F5F7", "#000000"],
    ["secondary-grouped-background", "#FFFFFF", "#1D1D1F"],
    // Spec 10.2, untouched by the notes.
    ["separator", "rgba(60,60,67,0.29)", "rgba(84,84,88,0.60)"],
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

  it("font stack", () => {
    expect(token(light, "font-stack")).toBe(
      '-apple-system, BlinkMacSystemFont, system-ui, "Segoe UI", Roboto, sans-serif',
    );
  });

  // Size / line height in px, as the spec and the notes give them; the file must say them
  // in rem. The notes' small sizes (14 and 12) replace the spec's 15 and 13. Tracking is
  // the notes' for 17, 14 and 12 and the font's own for the rest.
  const type: [string, number, number, number, string][] = [
    ["large-title", 34, 41, 600, "normal"],
    ["question", 32, 36, 600, "normal"],
    ["title-1", 28, 34, 400, "normal"],
    ["title-2", 22, 28, 400, "normal"],
    ["title-3", 20, 25, 400, "normal"],
    ["headline", 17, 25, 600, "-0.022em"],
    ["body", 17, 25, 400, "-0.022em"],
    ["button", 17, 20, 400, "-0.022em"],
    ["callout", 16, 21, 400, "normal"],
    ["subheadline", 14, 20, 400, "-0.016em"],
    ["caption", 12, 16, 400, "-0.01em"],
  ];
  it.each(type)(
    "type style %s is %d/%d at %d, tracking %s",
    (name, size, line, weight, tracking) => {
      expect(token(light, `font-${name}`)).toBe(
        `${weight} ${size / 16}rem/${line / 16}rem var(--font-stack)`,
      );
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

  it("the question is 40/44 above 1068 wide", () => {
    expect(afterRoot).toContain(
      "@media (min-width: 1069px) {\n  :root {\n    --font-question: 600 2.5rem/2.75rem var(--font-stack);\n  }\n}",
    );
  });

  it.each([
    ["focus-ring", "2px"],
    ["focus-offset", "1px"],
    ["radius-pill", "980px"],
    ["button-pad-y", "11px"],
    ["button-pad-x", "21px"],
    ["target", "44px"],
  ])("shape: %s is %s", (name, value) => {
    expect(token(light, name)).toBe(value);
  });
});

describe("one set of colours, two themes", () => {
  it("follows the system, and data-theme on the root forces light or dark", () => {
    expect(tokensCss.slice(0, rootEnd)).toContain(
      ":root {\n  color-scheme: light dark;\n",
    );
    expect(afterRoot).toContain(
      ':root[data-theme="light"] {\n  color-scheme: light;\n}',
    );
    expect(afterRoot).toContain(
      ':root[data-theme="dark"] {\n  color-scheme: dark;\n}',
    );
  });

  it("writes each colour once: nothing after the first rule sets a colour", () => {
    expect(tokensCss).not.toContain("prefers-color-scheme");
    expect([...declarations(afterRoot).keys()].sort()).toEqual([
      "action-justify",
      "font-question",
      "gutter",
      "sheet-form",
      "stage-top",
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

  it("every rule that sets a type style sets its tracking on the next line", () => {
    const files = Object.entries(sources).filter(
      ([path]) => path !== "./tokens.css",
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
  const breakpoint = /^@media \((?:min|max)-width: 834px\) \{$/;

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

  it("allows the breakpoint, percentages, unitless numbers and token references", () => {
    const fine = [
      "@media (min-width: 834px) {",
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
    ["sheet"],
    ["background"],
    ["grouped-background"],
    ["grouped-background", "secondary-grouped-background"],
  ];
  const pairs: [string, string[]][] = [
    ...pages.flatMap((page): [string, string[]][] => [
      ["label", page],
      ["secondary-text", page],
      ["tint-text", page],
      ["destructive-text", page],
      ["label", [...page, "fill"]], // segmented control track, skeleton
      ["label", [...page, "tint-wash"]], // selected question option
      ["label", [...page, "bar", "tint-wash"]], // current sidebar item
      ["tint-text", [...page, "bar", "tint-wash"]],
      ["label", [...page, "bar"]], // navigation and tab bars
      ["secondary-text", [...page, "bar"]],
      ["tint-text", [...page, "bar"]],
    ]),
    // A list row that acts, pressed.
    [
      "tint-text",
      ["grouped-background", "secondary-grouped-background", "tint-wash"],
    ],
    ["label", ["overlay"]], // toast, a plane above the bars
    ["tint-text", ["overlay"]],
    ["on-tint", ["tint-fill"]], // primary button
    ["on-tint", ["tint-fill-hover"]], // primary and secondary button under the pointer
    ["on-tint", ["tint-fill-pressed"]], // primary button, pressed
    ["label", ["thumb"]], // segmented control selection
    ["label", ["bar-solid"]],
    ["secondary-text", ["bar-solid"]],
    ["tint-text", ["bar-solid"]],
  ];

  describe.each([
    ["light", light],
    ["dark", dark],
  ])("%s", (_, theme) => {
    it.each(pairs)("%s on %j", (text, surfaces) => {
      expect(contrast(theme, text, surfaces)).toBeGreaterThanOrEqual(4.5);
    });
  });

  it("the check can fail: the spec's warning as text on white is below AA", () => {
    expect(contrast(light, "warning", ["background"])).toBeLessThan(4.5);
    expect(contrast(light, "secondary-label", ["background"])).toBeLessThan(
      4.5,
    );
  });
});
