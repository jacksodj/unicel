// ESLint flat config (ESLint 9). Uses only the plugins declared in package.json:
// @typescript-eslint (parser + plugin), react-hooks and react-refresh.
import tsParser from '@typescript-eslint/parser';
import tsPlugin from '@typescript-eslint/eslint-plugin';
import reactHooks from 'eslint-plugin-react-hooks';
import reactRefresh from 'eslint-plugin-react-refresh';

export default [
  {
    ignores: [
      'dist/**',
      // Cargo build output (the workspace target directory lives at the root).
      'target/**',
      'target-*/**',
      'node_modules/**',
      'src-tauri/**',
      '.claude/**',
      'docs/**',
      'examples/**',
      'requirements/**',
      'scripts/**',
    ],
  },
  // typescript-eslint's recommended set: parser, plugin, and the core-rule
  // overrides for TypeScript (e.g. no-undef off, since tsc checks names).
  ...tsPlugin.configs['flat/recommended'],
  {
    files: ['**/*.{ts,tsx}'],
    languageOptions: {
      parser: tsParser,
      ecmaVersion: 2020,
      sourceType: 'module',
      parserOptions: { ecmaFeatures: { jsx: true } },
    },
    plugins: {
      'react-hooks': reactHooks,
      'react-refresh': reactRefresh,
    },
    rules: {
      ...reactHooks.configs.recommended.rules,
      'react-refresh/only-export-components': ['warn', { allowConstantExport: true }],
      '@typescript-eslint/no-unused-vars': [
        'error',
        { argsIgnorePattern: '^_', varsIgnorePattern: '^_' },
      ],
    },
  },
  {
    // Tests may export helpers and render several components per file.
    files: ['src/**/*.test.{ts,tsx}', 'src/test/**'],
    rules: {
      'react-refresh/only-export-components': 'off',
    },
  },
];
