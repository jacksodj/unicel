// js-yaml is not a direct dependency: it comes with ESLint (through
// @eslint/eslintrc) and is used only by src/test/release-workflows.test.ts to
// parse the GitHub workflow files. This declares the one function used.
declare module 'js-yaml' {
  export function load(text: string): unknown;
}
