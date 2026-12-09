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
  groupInstallations,
  hasUpdateAvailable,
  initialState,
  markChecking,
  markListLoading,
  nearestZoomValue,
  selectTarget,
  statusSummary,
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

test('catalog covers all seven coding-agent harnesses with unique ids', () => {
  assert.equal(HARNESS_CATALOG.length, 7);
  const ids = new Set(HARNESS_CATALOG.map((entry) => entry.id));
  assert.equal(ids.size, 7);
  assert.ok(ids.has('claude_code'));
  assert.ok(ids.has('codex'));
  assert.ok(ids.has('opencode'));
  assert.ok(ids.has('pi'));
  assert.ok(ids.has('hermes'));
  assert.ok(ids.has('deepseek_harness'));
  assert.ok(ids.has('antigravity'));
});

test('startup and list transitions drive status summary accurately', () => {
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
        display: 'Codex',
        method: 'none',
        name: 'Codex',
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
});

test('grouping, filtering, selection and stale-describe guarding work cleanly', () => {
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
  const codexMissing = sampleRecord({
    target: 'codex',
    harness: 'codex',
    display: 'Codex',
    method: 'none',
    name: 'Codex',
    executable: null,
    version: null,
    active: false,
    status: 'not_found',
  });

  const allGroups = groupInstallations(HARNESS_CATALOG, [claude, portable, codexMissing], '');
  assert.equal(allGroups.length, 7);
  const claudeGroup = allGroups[0]!;
  assert.equal(claudeGroup.id, 'claude_code');
  assert.equal(claudeGroup.installedCount, 2);
  assert.equal(claudeGroup.portableCount, 1);
  assert.equal(claudeGroup.activeVersion, '2.1.330');
  assert.equal(claudeGroup.hasUpdate, true);
  assert.equal(claudeGroup.hasAttention, true);
  assert.equal(hasUpdateAvailable(claude), true);
  assert.equal(hasUpdateAvailable(codexMissing), false);

  const portableSearch = groupInstallations(HARNESS_CATALOG, [claude, portable, codexMissing], 'claude-work');
  assert.equal(portableSearch.length, 1);
  assert.equal(portableSearch[0]!.records.length, 1);
  assert.equal(portableSearch[0]!.records[0]!.target, 'D:\\Portables\\claude-work');

  const dshSearch = groupInstallations(HARNESS_CATALOG, [claude, portable, codexMissing], 'dsh');
  assert.deepEqual(dshSearch.map((group) => group.id), ['deepseek_harness']);

  let state = applyListSuccess(initialState(), {
    schema: 'vago.installations/1',
    installations: [claude, portable, codexMissing],
  });
  state = selectTarget(state, portable.target);
  assert.equal(state.inspectorOpen, true);
  assert.equal(findRecord(state.installations, state.selectedTarget)?.folder, portable.folder);

  // Stale description for another target must be ignored.
  const staleDesc: InstallationDescription = {
    schema: 'vago.description/1',
    installation: claude,
    inspection: { parts: [], credential_overrides: [], co_tenants: [], services: [], outside_writes: [] },
  };
  assert.equal(applyDescribeSuccess(state, staleDesc).description, null);
  assert.equal(applyDescribeError(state, claude.target, 'stale error').describeError, null);

  const matchingDesc: InstallationDescription = {
    schema: 'vago.description/1',
    installation: portable,
    inspection: { parts: [], credential_overrides: [], co_tenants: [], services: [], outside_writes: [] },
  };
  state = applyDescribeSuccess(state, matchingDesc);
  assert.equal(state.describeStatus, 'ready');
  assert.equal(state.description?.installation.target, portable.target);

  state = toggleInspector(state);
  assert.equal(state.inspectorOpen, false);
});

test('formatBytes and nearestZoomValue format values predictably', () => {
  assert.equal(formatBytes(0), '0 B');
  assert.equal(formatBytes(512), '512 B');
  assert.equal(formatBytes(1536), '1.5 KB');
  assert.equal(formatBytes(2 * 1024 * 1024), '2.0 MB');
  assert.equal(formatBytes(3 * 1024 * 1024 * 1024), '3.0 GB');

  assert.equal(nearestZoomValue(1.0), '1');
  assert.equal(nearestZoomValue(1.19), '1.2');
  assert.equal(nearestZoomValue(1.5), '1.5');
  assert.equal(nearestZoomValue(2.0), '1');
});
