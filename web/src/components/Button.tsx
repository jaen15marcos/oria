import { useAnimate, useReducedMotion } from "motion/react";
import { useEffect, type ComponentProps } from "react";
import { pulse } from "../motion";
import { Link } from "../router";
import "./Button.css";

// Fixed roles: one primary per screen; a destructive action is never the primary.
type Role =
  | { variant: "primary"; destructive?: false }
  | { variant: "secondary" | "plain"; destructive?: boolean };

/** The standard pill, the larger one of a hero, or the small one that stands in a bar. */
type Size = "large" | "small";

function classes(variant: string, destructive?: boolean, size?: Size): string {
  return `button button-${variant}${destructive ? " button-destructive" : ""}${size ? ` button-${size}` : ""}`;
}

export type ButtonProps = Role &
  Omit<ComponentProps<"button">, "className" | "style" | "ref"> & {
    size?: Size;
    /** Set when the action has succeeded: the button confirms with one brief pulse. */
    succeeded?: boolean;
  };

export function Button({
  variant,
  destructive,
  size,
  succeeded = false,
  type = "button",
  ...rest
}: ButtonProps) {
  const [scope, animate] = useAnimate<HTMLButtonElement>();
  const reduced = useReducedMotion();

  useEffect(() => {
    if (!succeeded) return;
    if (!reduced) animate(scope.current, { scale: [1, 1.06, 1] }, pulse);
  }, [succeeded, reduced, scope, animate]);

  return (
    <button
      ref={scope}
      type={type}
      className={classes(variant, destructive, size)}
      data-pulsed={succeeded || undefined}
      {...rest}
    />
  );
}

/** A link to a screen of this app that looks like a button: the way into a flow. */
export function ButtonLink({
  variant,
  size,
  ...rest
}: {
  variant: "primary" | "secondary" | "plain";
  size?: Size;
} & Omit<ComponentProps<typeof Link>, "className" | "style">) {
  return <Link className={classes(variant, false, size)} {...rest} />;
}
