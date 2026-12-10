import assert from 'node:assert/strict';
import test from 'node:test';
import { HARNESS_CATALOG } from '../src/catalog.ts';
import {
  applyDescribeError,
  applyDescribeSuccess,
  applyListError,
  applyListSuccess,
  applyStartupError,
  applyStartupSuccess,
  findRecord,
  formatBytes,
  formatSize,
  groupInstallations,
  hasUpdateAvailable,
  initialState,
  markChecking,
  markListLoading,
  mergeInspectorRecord,
  nearestZoomValue,
  selectTarget,
  shortPartName,
  statusSummary,
  stripOuterQuotes,
  toggleInspector,
} from '../src/state.ts';
import type { InstallationDescription, InstallationRecord } from '../src/types.ts';

function sampleRecord(overrides: Partial<InstallationRecord>): InstallationRecord {
  return {
    target: 'claude_code',
    harness: 'claude_code',
    display: 'Claude Code',
    kind: 'system',
    bundled: false,
    method: 'native',
    name: 'Claude Code',
    folder: null,
    executable: { path: '/usr/local/bin/claude' },
    version: '2.1.330',
    latest_version: null,
    home: {
      path: '/home/user/.claude',
      source: 'default',
      conflicts: [],
      exists: true,
      size_bytes: 2048,
      login_present: true,
    },
    config: null,
    active: true,
    status: 'ok',
    origin: 'system',
    moved: false,
    ...overrides,
  };
}

test('catalog covers all seven coding-agent harnesses with aligned display names', () => {
  assert.equal(HARNESS_CATALOG.length, 7);
  const ids = new Set(HARNESS_CATALOG.map((entry) => entry.id));
  assert.equal(ids.size, 7);
  assert.equal(HARNESS_CATALOG.find((e) => e.id === 'codex')?.display, 'Codex CLI');
  assert.equal(HARNESS_CATALOG.find((e) => e.id === 'hermes')?.display, 'Hermes Agent');
});

test('startup, list, warnings and update errors drive status summary accurately', () => {
  const start = initialState();
  assert.equal(statusSummary(start).tone, 'info');

  const failed = applyStartupError(start, 'vago.exe is missing');
  assert.equal(failed.cliStatus, 'error');
  assert.equal(statusSummary(failed).tone, 'danger');
  assert.match(statusSummary(failed).message, /missing/);

  const retrying = markChecking(failed);
  assert.equal(retrying.cliStatus, 'checking');
  assert.equal(retrying.cliError, null);

  const ready = applyStartupSuccess(retrying, {
    cli_path: 'C:\\Vago\\vago.exe',
    identity: { name: 'vago', version: '0.1.0', target: 'x86_64-pc-windows-msvc' },
  });
  assert.equal(ready.cliStatus, 'ready');

  const loading = markListLoading(ready, false);
  assert.equal(statusSummary(loading).badge, 'Discovering');

  const listFailed = applyListError(loading, 'permission denied');
  assert.equal(statusSummary(listFailed).tone, 'danger');
  assert.match(statusSummary(listFailed).message, /permission denied/);

  const populated = applyListSuccess(loading, {
    schema: 'vago.installations/1',
    installations: [
      sampleRecord({ latest_version: '2.1.332' }),
      sampleRecord({
        target: 'D:\\Portables\\claude-work',
        kind: 'portable',
        method: 'portable',
        name: 'Claude Code (work)',
        folder: 'D:\\Portables\\claude-work',
        active: false,
        origin: 'vago_portable',
      }),
      sampleRecord({
        target: 'codex',
        harness: 'codex',
        display: 'Codex CLI',
        method: 'none',
        name: 'Codex CLI',
        executable: null,
        version: null,
        active: false,
        status: 'not_found',
      }),
    ],
  });
  assert.equal(populated.listStatus, 'ready');
  assert.equal(populated.selectedTarget, 'claude_code');
  const summary = statusSummary(populated);
  assert.equal(summary.tone, 'success');
  assert.match(summary.message, /1 of 7 harnesses found/);
  assert.match(summary.message, /1 update available/);
  assert.match(summary.meta, /2 installed · 1 portable/);

  const withFeedErrors = applyListSuccess(populated, {
    schema: 'vago.installations/1',
    installations: populated.installations,
    update_errors: { claude_code: 'network unreachable' },
  });
  assert.equal(statusSummary(withFeedErrors).tone, 'warning');
  assert.match(statusSummary(withFeedErrors).message, /1 feed failed/);
});

test('grouping keeps unknown-harness portables visible and mergeInspectorRecord overlays latest_version', () => {
  const claude = sampleRecord({ latest_version: '2.1.332' });
  const unknownPortable = sampleRecord({
    target: 'D:\\Portables\\orphan',
    harness: 'unknown',
    display: 'unknown',
    kind: 'portable',
    method: 'portable',
    name: 'unknown (orphan)',
    folder: 'D:\\Portables\\orphan',
    executable: null,
    version: null,
    active: false,
    status: 'missing',
    origin: 'vago_portable',
  });

  const groups = groupInstallations(HARNESS_CATALOG, [claude, unknownPortable], '');
  assert.equal(groups.length, 8);
  const overflow = groups.find((g) => g.id === 'unknown');
  assert.ok(overflow);
  assert.equal(overflow.display, 'Other portables');
  assert.equal(overflow.records.length, 1);
  assert.equal(overflow.hasAttention, true);

  const staleDesc: InstallationDescription = {
    schema: 'vago.description/1',
    installation: sampleRecord({ latest_version: null }),
    inspection: { parts: [], credential_overrides: [], co_tenants: [], services: [], outside_writes: [] },
  };
  const merged = mergeInspectorRecord(claude, staleDesc);
  assert.equal(merged?.latest_version, '2.1.332');

  let state = applyListSuccess(initialState(), {
    schema: 'vago.installations/1',
    installations: [claude],
  });
  state = selectTarget(state, claude.target);
  state = applyDescribeSuccess(state, staleDesc);
  assert.ok(state.description !== null);
  const invalidated = applyListSuccess(state, { schema: 'vago.installations/1', installations: [claude] }, true);
  assert.equal(invalidated.description, null);
  assert.equal(invalidated.describeStatus, 'idle');
});

test('filtering, selection, stale-describe guard and Windows path helpers work cleanly', () => {
  const claude = sampleRecord({ latest_version: '2.1.332' });
  const portable = sampleRecord({
    target: 'D:\\Portables\\claude-work',
    kind: 'portable',
    method: 'portable',
    name: 'Claude Code (work)',
    folder: 'D:\\Portables\\claude-work',
    active: false,
    origin: 'vago_portable',
    moved: true,
  });

  const portableSearch = groupInstallations(HARNESS_CATALOG, [claude, portable], 'claude-work');
  assert.equal(portableSearch.length, 1);
  assert.equal(portableSearch[0]!.records[0]!.target, portable.target);
  assert.equal(hasUpdateAvailable(claude), true);

  let state = applyListSuccess(initialState(), {
    schema: 'vago.installations/1',
    installations: [claude, portable],
  });
  state = selectTarget(state, portable.target);
  assert.equal(state.inspectorOpen, true);
  assert.equal(findRecord(state.installations, state.selectedTarget)?.folder, portable.folder);

  const staleDesc: InstallationDescription = {
    schema: 'vago.description/1',
    installation: claude,
    inspection: { parts: [], credential_overrides: [], co_tenants: [], services: [], outside_writes: [] },
  };
  assert.equal(applyDescribeSuccess(state, staleDesc).description, null);
  assert.equal(applyDescribeError(state, claude.target, 'stale error').describeError, null);

  state = toggleInspector(state);
  assert.equal(state.inspectorOpen, false);

  assert.equal(stripOuterQuotes('  "D:\\Portables\\work"  '), 'D:\\Portables\\work');
  assert.equal(stripOuterQuotes('/home/user/boxes'), '/home/user/boxes');
  assert.equal(
    shortPartName('C:\\Users\\Alice\\.pi\\agent\\tmp\\extensions', 'c:\\users\\alice\\.pi\\agent'),
    'tmp/extensions',
  );
  assert.equal(
    shortPartName('/home/alice/.claude/settings.json', '/home/alice/.claude'),
    'settings.json',
  );
});

test('formatBytes and nearestZoomValue format values predictably', () => {
  assert.equal(formatBytes(0), '0 B');
  assert.equal(formatBytes(512), '512 B');
  assert.equal(formatBytes(1536), '1.5 KB');
  assert.equal(formatBytes(2 * 1024 * 1024), '2.0 MB');
  assert.equal(formatBytes(3 * 1024 * 1024 * 1024), '3.0 GB');
  assert.equal(formatSize(1536), '1.5 KB');
  assert.equal(formatSize(1536, false), '1.5 KB');
  assert.equal(formatSize(1536, true), '≥ 1.5 KB');

  assert.equal(nearestZoomValue(1.0), '1');
  assert.equal(nearestZoomValue(1.19), '1.2');
  assert.equal(nearestZoomValue(1.5), '1.5');
  assert.equal(nearestZoomValue(2.0), '1');
});

test('an update is offered only for a newer version than the one installed', () => {
  const at = (version: string, latest: string) => ({ version, latest_version: latest }) as InstallationRecord;
  assert.equal(hasUpdateAvailable(at('2.1.332', '2.1.337')), true);
  assert.equal(hasUpdateAvailable(at('2.1.337', '2.1.337')), false);
  assert.equal(hasUpdateAvailable(at('2.1.341', '2.1.337')), false, 'a newer channel is not behind');
  assert.equal(hasUpdateAvailable(at('2.1.10', '2.1.9')), false, 'numbers, not text');
  assert.equal(hasUpdateAvailable(at('0.2.2-rc.5', '0.2.2')), true, 'a pre-release is before its release');
  assert.equal(hasUpdateAvailable(at('0.2.2', '0.2.2-rc.5')), false);
  assert.equal(hasUpdateAvailable(at('v0.23.5', '0.23.6')), true);
});
