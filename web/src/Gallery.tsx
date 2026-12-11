import { Briefcase, Inbox, LayoutGrid, Sparkles, User } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { AppShell } from "./components/AppShell";
import { Button, ButtonLink } from "./components/Button";
import { EmptyState } from "./components/EmptyState";
import {
  GroupedList,
  GroupedListRow,
  GroupedListSwitch,
} from "./components/GroupedList";
import { NavigationBar } from "./components/NavigationBar";
import { ProgressRing } from "./components/ProgressRing";
import { QuestionCard } from "./components/QuestionCard";
import { SearchablePicker } from "./components/SearchablePicker";
import { SegmentedControl } from "./components/SegmentedControl";
import { FullScreenCover, Sheet } from "./components/Sheet";
import { Skeleton } from "./components/Skeleton";
import { TextField } from "./components/TextField";
import { useToast } from "./components/Toast";
import "./Gallery.css";

const navigation = [
  { label: "Controls", href: "#controls", icon: <LayoutGrid />, current: true },
  { label: "Forms", href: "#forms", icon: <User /> },
  { label: "Lists", href: "#lists", icon: <Briefcase /> },
  { label: "Feedback", href: "#feedback", icon: <Sparkles /> },
];

const roles = [
  "Accountant",
  "Data scientist",
  "Financial analyst",
  "Machine learning engineer",
  "Product manager",
  "Software engineer",
];

const searchStages = [
  { value: "now", label: "Applying now" },
  { value: "selective", label: "Open but selective" },
  { value: "later", label: "Planning ahead" },
] as const;

type Theme = "auto" | "light" | "dark";

/** Forces the light or dark tokens through data-theme on the root, or follows the system. */
function useTheme(): [Theme, (theme: Theme) => void] {
  const [theme, setTheme] = useState<Theme>("auto");
  useEffect(() => {
    const root = document.documentElement;
    if (theme === "auto") delete root.dataset.theme;
    else root.dataset.theme = theme;
  }, [theme]);
  return [theme, setTheme];
}

function Example({
  name,
  id,
  children,
}: {
  name: string;
  id?: string;
  children: ReactNode;
}) {
  return (
    <section className="gallery-example" id={id}>
      <h2 className="gallery-name">{name}</h2>
      {children}
    </section>
  );
}

/** Every first component of spec 10.3, in its states. The design reviewer judges this page. */
export function Gallery() {
  const [emails, setEmails] = useState(true);
  const toast = useToast();
  const [theme, setTheme] = useTheme();
  const [period, setPeriod] = useState<"weekly" | "monthly">("weekly");
  const [portal, setPortal] = useState<"candidate" | "employer">("candidate");
  const [email, setEmail] = useState("");
  const [role, setRole] = useState<string | null>(null);
  const [stage, setStage] = useState<
    (typeof searchStages)[number]["value"] | null
  >(null);
  const [step, setStep] = useState(1);
  const [approved, setApproved] = useState(2);
  const [saved, setSaved] = useState(false);
  const [overlay, setOverlay] = useState<"sheet" | "cover" | null>(null);
  const close = (open: boolean) => setOverlay((now) => (open ? now : null));

  return (
    <AppShell label="Gallery" items={navigation}>
      <NavigationBar title="Components" />
      <div className="gallery">
        <Example name="Appearance">
          <SegmentedControl
            label="Appearance"
            value={theme}
            onChange={setTheme}
            options={[
              { value: "auto", label: "Automatic" },
              { value: "light", label: "Light" },
              { value: "dark", label: "Dark" },
            ]}
          />
        </Example>

        <Example name="Navigation bar">
          <p className="gallery-note">
            The large title above collapses into the bar when you scroll.
          </p>
        </Example>

        <Example name="Tab bar and sidebar">
          <p className="gallery-note">
            A tab bar at the bottom on a phone, a sidebar on a wider screen.
            Same items, same order.
          </p>
        </Example>

        <Example name="Buttons" id="controls">
          <div className="gallery-actions">
            <Button
              variant="secondary"
              succeeded={saved}
              onClick={() => {
                setSaved(true);
                toast({ message: "Saved" });
              }}
            >
              Save
            </Button>
            <Button variant="secondary">Edit answers</Button>
            {/* A link drawn as a button, in the size of a hero and the size of a bar. */}
            <ButtonLink variant="secondary" size="large" to="/gallery">
              Large, for a hero
            </ButtonLink>
            <ButtonLink variant="secondary" size="small" to="/gallery">
              Small, for a bar
            </ButtonLink>
            <Button variant="plain">Skip for now</Button>
            <Button variant="secondary" disabled>
              Not available
            </Button>
            <Button variant="plain" destructive>
              Delete account
            </Button>
          </div>
        </Example>

        <Example name="Segmented control">
          <div className="gallery-stack">
            <SegmentedControl
              label="Billing period"
              value={period}
              onChange={setPeriod}
              options={[
                { value: "weekly", label: "Weekly" },
                { value: "monthly", label: "Monthly" },
              ]}
            />
            <SegmentedControl
              label="Portal"
              value={portal}
              onChange={setPortal}
              options={[
                { value: "candidate", label: "Candidate" },
                { value: "employer", label: "Employer" },
              ]}
            />
          </div>
        </Example>

        <Example name="Text field" id="forms">
          <div className="gallery-stack">
            <TextField
              label="Application email"
              type="email"
              inputMode="email"
              autoComplete="email"
              value={email}
              onChange={setEmail}
              validate={(value) =>
                value === "" || value.includes("@")
                  ? undefined
                  : "Enter an email address, like sam@example.com"
              }
            />
            <TextField
              label="Phone"
              type="tel"
              inputMode="tel"
              autoComplete="tel"
              value="604 555"
              onChange={() => undefined}
              error="Enter all ten digits"
            />
          </div>
        </Example>

        <Example name="Searchable picker">
          <SearchablePicker
            label="Role"
            placeholder="Search roles"
            options={roles}
            value={role}
            onChange={setRole}
            noMatch={{
              message: "The beta supports Tech, Finance and Accounting.",
              label: "Join the waitlist",
              onClick: () => toast({ message: "You are on the waitlist" }),
            }}
          />
        </Example>

        <Example name="Question card">
          <QuestionCard
            level={3}
            step={step}
            question="Where are you in your search?"
            options={[...searchStages]}
            value={stage}
            onChange={setStage}
            onContinue={() => setStep((now) => (now % 10) + 1)}
          />
        </Example>

        <Example name="Grouped list" id="lists">
          <GroupedList header="Applications" level={3}>
            <GroupedListRow
              title="Data scientist"
              detail="Sent"
              href="#lists"
            />
            <GroupedListRow
              title="Financial analyst"
              detail="Waiting for you"
              href="#lists"
            />
            <GroupedListRow
              title="Show closed roles"
              onClick={() => toast({ message: "Showing closed roles" })}
            />
            <GroupedListRow title="Updated" detail="Today" />
          </GroupedList>
          <GroupedList
            header="Settings"
            level={3}
            footer="One line under a group says what its rows mean."
          >
            <GroupedListSwitch
              title="Email me"
              checked={emails}
              onChange={setEmails}
            />
            <GroupedListRow title="Download my data" href="#lists" download />
            <GroupedListRow
              title="Delete account"
              destructive
              onClick={() => toast({ message: "Nothing was deleted" })}
            />
          </GroupedList>
        </Example>

        <Example name="Skeleton">
          <Skeleton label="Loading applications" rows={3} />
        </Example>

        <Example name="Empty state">
          <EmptyState
            level={3}
            icon={<Inbox />}
            title="No applications yet"
            help="Approve a match and it will appear here."
            action={{
              label: "See matches",
              onClick: () => toast({ message: "No matches in the gallery" }),
            }}
          />
        </Example>

        <Example name="Progress ring" id="feedback">
          <div className="gallery-row">
            <ProgressRing
              value={(approved / 5) * 100}
              label="Applications approved today"
            />
            <Button
              variant="secondary"
              onClick={() => setApproved((now) => (now % 5) + 1)}
            >
              Approve one more
            </Button>
          </div>
        </Example>

        <Example name="Toast">
          <div className="gallery-actions">
            <Button
              variant="secondary"
              onClick={() => toast({ message: "Application approved" })}
            >
              Show a toast
            </Button>
            <Button
              variant="secondary"
              onClick={() =>
                toast({
                  message: "Match hidden",
                  action: {
                    label: "Undo",
                    onClick: () => toast({ message: "Match restored" }),
                  },
                })
              }
            >
              Show a toast with an action
            </Button>
          </div>
        </Example>

        <Example name="Sheet and full-screen cover">
          <div className="gallery-actions">
            <Button variant="secondary" onClick={() => setOverlay("sheet")}>
              Open a sheet
            </Button>
            <Button variant="secondary" onClick={() => setOverlay("cover")}>
              Open a full-screen cover
            </Button>
          </div>
          <Sheet
            open={overlay === "sheet"}
            onOpenChange={close}
            title="Edit this answer"
          >
            <p className="gallery-note">
              A sheet slides up over the dimmed page and keeps the focus inside.
            </p>
          </Sheet>
          <FullScreenCover
            open={overlay === "cover"}
            onOpenChange={close}
            title="Practice interview"
          >
            <p className="gallery-note">
              A cover takes the whole screen for a flow with its own steps.
            </p>
          </FullScreenCover>
        </Example>
      </div>
    </AppShell>
  );
}
