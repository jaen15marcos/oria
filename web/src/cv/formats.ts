/** The parts a CV is made of, as the evidence read from a CV holds them. */
export type SectionKey =
  "summary" | "experience" | "education" | "skills" | "projects";

export type FormatKey =
  | "classic"
  | "modern"
  | "minimal"
  | "executive"
  | "editorial"
  | "technical"
  | "sidebar"
  | "plain";

export type CvFormat = {
  key: FormatKey;
  name: string;
  /** One line on how it looks and whom it suits. */
  note: string;
  /**
   * One column, read top to bottom: an application system that reads a CV by machine gets
   * the lines in order. Checked by reading the printed page's text back.
   */
  oneColumn: boolean;
  /** The sections in the order this format sets them. */
  main: SectionKey[];
  /** The sections set in a column beside the others, with the contact details. */
  aside?: SectionKey[];
  /** A heading this format words differently. */
  headings?: Partial<Record<SectionKey, string>>;
};

export const HEADINGS: Record<SectionKey, string> = {
  summary: "Profile",
  experience: "Experience",
  education: "Education",
  skills: "Skills",
  projects: "Projects",
};

/**
 * The eight formats. They differ in structure, not in a colour: the order of the sections,
 * where the dates and the contact details sit, one column or two, the typeface. The words
 * are the same in all of them. The same keys are in the server's `own_cv::FORMATS`.
 */
export const FORMATS: CvFormat[] = [
  {
    key: "classic",
    name: "Classic",
    note: "Serif and centred, the way a CV has long looked. At home in law, finance and government.",
    oneColumn: true,
    main: ["summary", "experience", "education", "skills", "projects"],
  },
  {
    key: "modern",
    name: "Modern",
    note: "A strong name, firm rules, contact details to one side. A safe choice for most offices.",
    oneColumn: true,
    main: ["summary", "experience", "projects", "education", "skills"],
  },
  {
    key: "minimal",
    name: "Minimal",
    note: "Light and airy, with the dates in the margin. For when the work speaks for itself.",
    oneColumn: true,
    main: ["summary", "experience", "education", "skills", "projects"],
  },
  {
    key: "executive",
    name: "Executive",
    note: "Opens with who you are and what you are good at, then each employer by name. For senior roles.",
    oneColumn: true,
    main: ["summary", "skills", "experience", "education", "projects"],
    headings: { skills: "Core strengths", experience: "Career" },
  },
  {
    key: "editorial",
    name: "Editorial",
    note: "A large name and a column of labels, set like a magazine page. For design, media and marketing.",
    oneColumn: false,
    main: ["summary", "experience", "projects", "education", "skills"],
    headings: { summary: "About" },
  },
  {
    key: "technical",
    name: "Technical",
    note: "Skills and projects first, set tight, with monospace for the details. For engineering and data.",
    oneColumn: true,
    main: ["summary", "skills", "projects", "experience", "education"],
    headings: { summary: "Summary" },
  },
  {
    key: "sidebar",
    name: "Sidebar",
    note: "Contact details, skills and education in a shaded column beside your experience.",
    oneColumn: false,
    main: ["summary", "experience", "projects"],
    aside: ["skills", "education"],
  },
  {
    key: "plain",
    name: "Plain",
    note: "Nothing but text in one column. The one to choose when a form reads your CV by machine.",
    oneColumn: true,
    main: ["summary", "skills", "experience", "education", "projects"],
    headings: { summary: "Summary" },
  },
];

export const format = (key: string): CvFormat =>
  FORMATS.find((one) => one.key === key) ?? (FORMATS[0] as CvFormat);
