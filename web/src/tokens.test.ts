import { describe, expect, it } from "vitest";
import tokensCss from "./tokens.css?raw";

type Rgba = [number, number, number, number];

const DARK = "@media (prefers-color-scheme: dark)";

function declarations(css: string): Map<string, string> {
  const found = new Map<string, string>();
  for (const match of css.matchAll(/--([\w-]+):\s*([^;]+);/g)) {
    found.set(match[1] as string, (match[2] as string).trim());
  }
  return found;
}

const split = tokensCss.indexOf(DARK);
const light = declarations(tokensCss.slice(0, split));
const dark = new Map([...light, ...declarations(tokensCss.slice(split))]);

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

describe("tokens.css holds the values of spec 10.2", () => {
  const table: [string, string, string][] = [
    ["tint", "#007AFF", "#0A84FF"],
    ["label", "#000000", "#FFFFFF"],
    ["secondary-label", "rgba(60,60,67,0.60)", "rgba(235,235,245,0.60)"],
    ["tertiary-label", "rgba(60,60,67,0.30)", "rgba(235,235,245,0.30)"],
    ["background", "#FFFFFF", "#000000"],
    ["grouped-background", "#F2F2F7", "#000000"],
    ["secondary-grouped-background", "#FFFFFF", "#1C1C1E"],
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

  // Size / line height in px, as the spec gives them; the file must say them in rem.
  const type: [string, number, number, number][] = [
    ["large-title", 34, 41, 400],
    ["title-1", 28, 34, 400],
    ["title-2", 22, 28, 400],
    ["title-3", 20, 25, 400],
    ["headline", 17, 22, 600],
    ["body", 17, 22, 400],
    ["callout", 16, 21, 400],
    ["subheadline", 15, 20, 400],
    ["footnote", 13, 18, 400],
    ["caption", 12, 16, 400],
  ];
  it.each(type)("type style %s is %d/%d", (name, size, line, weight) => {
    expect(token(light, `font-${name}`)).toBe(
      `${weight} ${size / 16}rem/${line / 16}rem var(--font-stack)`,
    );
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
    /#[0-9a-f]{3,8}\b|\b(?:rgba?|hsla?|oklch|oklab|color-mix)\(|\d(?:px|rem|em)\b/i;
  const breakpoint = /^@media \((?:min|max)-width: 834px\) \{$/;

  function violations(files: [string, string][]): string[] {
    return files.flatMap(([path, text]) =>
      text
        .split("\n")
        .map((line, index) => ({
          line: line.trim(),
          where: `${path}:${index + 1}`,
        }))
        .filter(({ line }) => !breakpoint.test(line) && literal.test(line))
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
    ["grouped-background"],
    ["grouped-background", "secondary-grouped-background"],
  ];
  const pairs: [string, string[]][] = [
    ...pages.flatMap((page): [string, string[]][] => [
      ["label", page],
      ["secondary-text", page],
      ["tint-text", page],
      ["destructive-text", page],
      ["tint-text", [...page, "tint-wash"]], // secondary button
      ["destructive-text", [...page, "fill"]], // destructive secondary button
      ["label", [...page, "fill"]], // segmented control track, skeleton
      ["label", [...page, "tint-wash"]], // selected question option
      ["label", [...page, "bar", "tint-wash"]], // current sidebar item
      ["tint-text", [...page, "bar", "tint-wash"]],
      ["label", [...page, "bar"]], // navigation and tab bars
      ["secondary-text", [...page, "bar"]],
      ["tint-text", [...page, "bar"]],
    ]),
    ["on-tint", ["tint-fill"]], // primary button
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

  it("the check can fail: the spec's tint as text on white is below AA", () => {
    expect(contrast(light, "tint", ["background"])).toBeLessThan(4.5);
    expect(contrast(light, "secondary-label", ["background"])).toBeLessThan(
      4.5,
    );
  });
});
