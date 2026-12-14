// The GitHub Actions workflows: the ones GitHub runs (.github/workflows) and
// the copies kept in release/workflows, which the owner
// installs (this session cannot push workflow files; D60). Every file must
// parse, keep the job names that branch protection and the release process
// rely on, pin third-party actions to commits, and never use
// pull_request_target. The release workflow's secrets must be the ones the
// owner's set-up stores (listed below and in docs/RELEASING.md), so a renamed
// secret fails here rather than in a release run.
//
// YAML is parsed with js-yaml, which ESLint already brings in (no new
// dependency; see src/types/js-yaml.d.ts).
import { describe, expect, it } from 'vitest';
import { load } from 'js-yaml';

const installed = import.meta.glob('../../.github/workflows/*.{yml,yaml}', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;
const kept = import.meta.glob('../../release/workflows/*.{yml,yaml}', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

interface Step {
  uses?: string;
}
interface Job {
  name?: string;
  needs?: string | string[];
  steps?: Step[];
}
interface Workflow {
  on?: unknown;
  jobs: Record<string, Job>;
}

function parse(path: string, text: string): Workflow {
  const doc = load(text) as Workflow | null;
  if (!doc || typeof doc !== 'object' || !doc.jobs) {
    throw new Error(`${path} has no jobs`);
  }
  return doc;
}

function baseName(path: string): string {
  return path.split('/').pop() ?? path;
}

function byName(files: Record<string, string>): Record<string, Workflow> {
  return Object.fromEntries(
    Object.entries(files).map(([path, text]) => [baseName(path), parse(path, text)])
  );
}

function needsOf(job: Job | undefined): string[] {
  if (!job?.needs) return [];
  return Array.isArray(job.needs) ? job.needs : [job.needs];
}

const all = { ...installed, ...kept };

describe('workflow files', () => {
  it('finds the workflows in both folders', () => {
    expect(Object.keys(installed).map(baseName)).toEqual(
      expect.arrayContaining(['ci.yml', 'pr-checks.yml', 'release.yml'])
    );
    expect(Object.keys(kept).map(baseName).sort()).toEqual([
      'ci.yml',
      'pr-checks.yml',
      'release.yml',
    ]);
  });

  it('parses every file, and each has jobs', () => {
    for (const [path, text] of Object.entries(all)) {
      expect(() => parse(path, text), path).not.toThrow();
    }
  });

  it('never uses pull_request_target', () => {
    for (const [path, text] of Object.entries(all)) {
      const doc = parse(path, text);
      const triggers =
        typeof doc.on === 'object' && doc.on !== null ? Object.keys(doc.on) : [String(doc.on)];
      expect(triggers, path).not.toContain('pull_request_target');
    }
  });

  it('pins every third-party action to a full commit', () => {
    for (const [path, text] of Object.entries(all)) {
      for (const [jobId, job] of Object.entries(parse(path, text).jobs)) {
        for (const step of job.steps ?? []) {
          if (!step.uses || step.uses.startsWith('./')) continue;
          expect(step.uses, `${path} job ${jobId}`).toMatch(/^[\w.-]+\/[\w./-]+@[0-9a-f]{40}$/);
        }
      }
    }
  });

  it('keeps the merge gate job names (required status checks)', () => {
    for (const set of [byName(installed), byName(kept)]) {
      const gate = set['pr-checks.yml'];
      expect(gate).toBeDefined();
      for (const id of ['tests', 'secrets', 'vulnerabilities']) {
        expect(gate?.jobs[id]?.name).toBe(id);
      }
      expect(set['ci.yml']?.jobs.test).toBeDefined();
    }
  });
});

describe('release workflow (release/workflows/release.yml)', () => {
  const release = byName(kept)['release.yml'];
  const text = Object.entries(kept).find(([path]) => baseName(path) === 'release.yml')?.[1] ?? '';

  it('has the release jobs', () => {
    expect(Object.keys(release?.jobs ?? {}).sort()).toEqual(
      ['build-frontend', 'desktop', 'ios', 'prepare', 'publish', 'report'].sort()
    );
  });

  it('publishes after the desktop builds, without waiting for iOS', () => {
    const needs = needsOf(release?.jobs.publish);
    expect(needs).toContain('desktop');
    expect(needs).not.toContain('ios');
  });

  it('reads exactly the secrets the owner set-up stores, plus the optional Windows ones', () => {
    const used = new Set([...text.matchAll(/secrets\.([A-Z0-9_]+)/g)].map((m) => m[1]));
    used.delete('GITHUB_TOKEN');

    // The App Store Connect API key (docs/RELEASING.md, "One-time set-up").
    const written = ['APPLE_API_ISSUER', 'APPLE_API_KEY_ID', 'APPLE_API_PRIVATE_KEY'];
    // Developer ID signing, set before the API key existed.
    const existing = ['APPLE_CERTIFICATE', 'APPLE_CERTIFICATE_PASSWORD', 'APPLE_SIGNING_IDENTITY'];
    // Apple ID notarization, replaced by the API key (D60).
    const unused = ['APPLE_ID', 'APPLE_PASSWORD', 'APPLE_TEAM_ID'];
    // Windows signing is off until the owner adds these (docs/RELEASING.md).
    const optional = ['AZURE_CLIENT_ID', 'AZURE_CLIENT_SECRET', 'AZURE_TENANT_ID'];

    expect([...used].sort()).toEqual([...new Set([...written, ...existing, ...optional])].sort());
    for (const name of unused) {
      expect(used.has(name), `${name} is meant to be unused`).toBe(false);
    }
  });
});
