// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: Apache-2.0

// ESLint's configuration, which `bazel build --config=lint` reads
// (third_party/lint/linters.bzl): ESLint's recommended rules, every warning an error.
import js from "@eslint/js";

export default [
  js.configs.recommended,
  {
    linterOptions: { reportUnusedDisableDirectives: "error" },
  },
  {
    // A .js file is a plain browser script, which a page holds inline: no
    // module, and the browser's document.
    files: ["**/*.js"],
    languageOptions: {
      sourceType: "script",
      globals: { document: "readonly" },
    },
  },
  {
    // A .mjs file is a module that Node runs, such as a test.
    files: ["**/*.mjs"],
    languageOptions: { sourceType: "module" },
  },
  {
    // Browser ES modules under ledare/view/ (bundled into inline IIFEs by
    // esbuild, and importable directly by Node unit tests).
    files: ["ledare/view/**/js/**/*.mjs", "ledare/view/layout/gds/*.mjs"],
    ignores: ["**/*_test.mjs"],
    languageOptions: {
      sourceType: "module",
      globals: { document: "readonly" },
    },
  },
];
