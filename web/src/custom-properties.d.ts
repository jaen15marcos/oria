import "react";

// A component may hand a number to its style sheet through a custom property (an order, a
// row); the values themselves stay in tokens.css.
declare module "react" {
  interface CSSProperties {
    [property: `--${string}`]: string | number | undefined;
  }
}
