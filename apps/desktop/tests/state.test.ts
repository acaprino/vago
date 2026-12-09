import assert from 'node:assert/strict';
import test from 'node:test';
import { HARNESS_CATALOG } from '../src/catalog.ts';
import {
  applyStartupError,
  applyStartupSuccess,
  filterHarnesses,
  findHarness,
  initialState,
  markChecking,
  nearestZoomValue,
  selectHarness,
  statusSummary,
  toggleInspector,
} from '../src/state.ts';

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

test('startup transitions update status summary cleanly', () => {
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
  assert.equal(statusSummary(ready).tone, 'success');
  assert.match(statusSummary(ready).message, /vago 0\.1\.0/);
});

test('harness selection, filtering and inspector toggle behave predictably', () => {
  const start = initialState();
  assert.equal(start.inspectorOpen, false);

  const selected = selectHarness(start, 'codex');
  assert.equal(selected.selectedHarness, 'codex');
  assert.equal(selected.inspectorOpen, true);
  assert.equal(findHarness(HARNESS_CATALOG, selected.selectedHarness)?.command, 'codex');

  const closed = toggleInspector(selected);
  assert.equal(closed.inspectorOpen, false);

  assert.equal(filterHarnesses(HARNESS_CATALOG, '').length, 7);
  assert.deepEqual(
    filterHarnesses(HARNESS_CATALOG, 'dsh').map((entry) => entry.id),
    ['deepseek_harness'],
  );
  assert.deepEqual(
    filterHarnesses(HARNESS_CATALOG, 'agy').map((entry) => entry.id),
    ['antigravity'],
  );
  assert.equal(filterHarnesses(HARNESS_CATALOG, 'nonexistent').length, 0);
});

test('nearestZoomValue rounds to supported zoom options and falls back to 100%', () => {
  assert.equal(nearestZoomValue(1.0), '1');
  assert.equal(nearestZoomValue(1.19), '1.2');
  assert.equal(nearestZoomValue(1.5), '1.5');
  assert.equal(nearestZoomValue(2.0), '1');
});
