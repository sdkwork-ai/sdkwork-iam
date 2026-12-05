import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import path from 'node:path';
import { createRequire } from 'node:module';

/**
 * Vite config for the enterprise-certification screenshot harness.
 *
 * The harness renders the *real* `@sdkwork/iam-pc-enterprise-certification`
 * components over a scripted gateway, so a screenshot shows the shipped UI rather
 * than a mock-up. It is a local visual-review tool, not an application root: it
 * lives under `tools/` and is never packaged.
 */
const repoRoot = path.resolve(__dirname, '../..');
const require = createRequire(import.meta.url);

export default defineConfig({
  root: __dirname,
  plugins: [react()],
  resolve: {
    // One React instance, or every hook in the component throws "Invalid hook
    // call": the linked workspace packages resolve React from the repository
    // root while the harness resolves it from its own node_modules.
    alias: {
      react: path.dirname(require.resolve('react/package.json')),
      'react-dom': path.dirname(require.resolve('react-dom/package.json')),
    },
    dedupe: ['react', 'react-dom'],
  },
  server: {
    // Workspace packages resolve from the repository root's node_modules, which
    // Vite must be allowed to read because the harness directory is not an
    // application root.
    fs: { allow: [repoRoot] },
    host: '127.0.0.1',
  },
  preview: {
    host: '127.0.0.1',
  },
});
