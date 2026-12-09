import jsxA11y from "eslint-plugin-jsx-a11y";
import reactHooks from "eslint-plugin-react-hooks";
import tseslint from "typescript-eslint";

export default tseslint.config(
  { ignores: ["dist", "coverage"] },
  ...tseslint.configs.strict,
  jsxA11y.flatConfigs.strict,
  reactHooks.configs.flat["recommended-latest"],
  {
    rules: {
      // Tests may not be narrowed or skipped (skills/test-strategy).
      "no-restricted-properties": [
        "error",
        {
          property: "only",
          message: "A committed test may not be narrowed with .only.",
        },
        { property: "skip", message: "A committed test may not be skipped." },
      ],
    },
  },
);
