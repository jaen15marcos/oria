import { useAnimate, useReducedMotion } from "motion/react";
import { useEffect, type ComponentProps } from "react";
import { pulse } from "../motion";
import "./Button.css";

// Fixed roles: one primary per screen; a destructive action is never the primary.
type Role =
  | { variant: "primary"; destructive?: false }
  | { variant: "secondary" | "plain"; destructive?: boolean };

export type ButtonProps = Role &
  Omit<ComponentProps<"button">, "className" | "style" | "ref"> & {
    /** Set when the action has succeeded: the button confirms with one brief pulse. */
    succeeded?: boolean;
  };

export function Button({
  variant,
  destructive,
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

  const className = `button button-${variant}${destructive ? " button-destructive" : ""}`;
  return (
    <button
      ref={scope}
      type={type}
      className={className}
      data-pulsed={succeeded || undefined}
      {...rest}
    />
  );
}
