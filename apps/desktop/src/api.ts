// Typed bridge to src-tauri commands with runtime IPC shape validation. In browser dev mode
// (`npm run dev`), returns a local preview fixture so screens can be inspected without the desktop executable.
import { invoke as tauriInvoke } from '@tauri-apps/api/core';
import { HARNESS_CATALOG } from './catalog.ts';
import type {
  CmdError,
  InstallationDescription,
  InstallationList,
  InstallationRecord,
  ScanReport,
  StartupInfo,
} from './types.ts';

export const inTauri = typeof (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ !== 'undefined';

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function assertStartupInfo(raw: unknown): StartupInfo {
  if (
    !isRecord(raw)
    || typeof raw.cli_path !== 'string'
    || !isRecord(raw.identity)
    || typeof raw.identity.name !== 'string'
    || typeof raw.identity.version !== 'string'
  ) {
    throw { kind: 'failed', message: 'Invalid startup payload returned by desktop host.' } satisfies CmdError;
  }
  return raw as unknown as StartupInfo;
}

function assertInstallationList(raw: unknown): InstallationList {
  if (!isRecord(raw) || typeof raw.schema !== 'string' || !Array.isArray(raw.installations)) {
    throw { kind: 'failed', message: 'Invalid installation list payload returned by vago list.' } satisfies CmdError;
  }
  return raw as unknown as InstallationList;
}

function assertInstallationDescription(raw: unknown): InstallationDescription {
  if (
    !isRecord(raw)
    || typeof raw.schema !== 'string'
    || !isRecord(raw.installation)
    || !isRecord(raw.inspection)
    || !Array.isArray(raw.inspection.parts)
  ) {
    throw { kind: 'failed', message: 'Invalid description payload returned by vago describe.' } satisfies CmdError;
  }
  return raw as unknown as InstallationDescription;
}

function assertScanReport(raw: unknown): ScanReport {
  if (!isRecord(raw) || typeof raw.schema !== 'string' || !Array.isArray(raw.found) || typeof raw.added !== 'number') {
    throw { kind: 'failed', message: 'Invalid scan payload returned by vago scan.' } satisfies CmdError;
  }
  return raw as unknown as ScanReport;
}

function previewInstallations(checkUpdates: boolean): InstallationList {
  const installations: InstallationRecord[] = HARNESS_CATALOG.map((entry, index) => {
    if (index === 0) {
      return {
        target: entry.id,
        harness: entry.id,
        display: entry.display,
        kind: 'system',
        bundled: false,
        method: 'native',
        name: entry.display,
        folder: null,
        executable: { path: `/usr/local/bin/${entry.command}` },
        version: '2.1.330',
        latest_version: checkUpdates ? '2.1.332' : null,
        home: {
          path: '~/.claude',
          source: 'default',
          conflicts: [],
          exists: true,
          size_bytes: 18_432_000,
          login_present: true,
        },
        config: { path: '~/.claude/plugins', source: 'default', default: true },
        active: true,
        status: 'ok',
        origin: 'system',
        moved: false,
      };
    }
    return {
      target: entry.id,
      harness: entry.id,
      display: entry.display,
      kind: 'system',
      bundled: false,
      method: 'none',
      name: entry.display,
      folder: null,
      executable: null,
      version: null,
      latest_version: null,
      home: {
        path: entry.homeSummary,
        source: 'default',
        conflicts: [],
        exists: false,
        size_bytes: 0,
        login_present: false,
      },
      config: null,
      active: false,
      status: 'not_found',
      origin: 'system',
      moved: false,
    };
  });
  return { schema: 'vago.installations/1', installations };
}

function previewAnswer(command: string, args?: Record<string, unknown>): unknown {
  if (command === 'startup') {
    return {
      cli_path: 'vago (browser preview)',
      identity: { name: 'vago', version: '0.1.0', target: 'browser-dev' },
    } satisfies StartupInfo;
  }
  if (command === 'list_installations') {
    return previewInstallations(Boolean(args?.checkUpdates));
  }
  if (command === 'describe_installation') {
    const target = String(args?.target ?? 'claude_code');
    const list = previewInstallations(false).installations;
    const record = list.find((item) => item.target === target) ?? list[0];
    if (!record) {
      throw { kind: 'not_found', message: `Installation not found: ${target}` } satisfies CmdError;
    }
    return {
      schema: 'vago.description/1',
      installation: record,
      inspection: {
        parts: record.home.exists
          ? [
              { path: '~/.claude/settings.json', kind: 'config', disposable: false, verified: true, exists: true, size_bytes: 2048 },
              { path: '~/.claude/debug', kind: 'log', disposable: true, verified: true, exists: true, size_bytes: 4_194_304 },
            ]
          : [],
        credential_overrides: [],
        co_tenants: [],
        services: [],
        outside_writes: ['Browser preview fixture (not live host data).'],
      },
    } satisfies InstallationDescription;
  }
  if (command === 'scan_folder') {
    const folder = String(args?.folder ?? '');
    return {
      schema: 'vago.scan/1',
      scanned_folders: folder ? [folder] : [],
      found: [],
      added: 0,
      registry_path: null,
    } satisfies ScanReport;
  }
  throw { kind: 'failed', message: `Unknown desktop command: ${command}` } satisfies CmdError;
}

async function invokeRaw(command: string, args?: Record<string, unknown>): Promise<unknown> {
  if (inTauri) return tauriInvoke<unknown>(command, args);
  if (!import.meta.env.DEV) {
    throw { kind: 'failed', message: 'Vago runs inside its desktop window.' } satisfies CmdError;
  }
  return previewAnswer(command, args);
}

export function errorText(error: unknown): string {
  if (error && typeof error === 'object' && 'message' in error) {
    return String((error as CmdError).message);
  }
  return String(error);
}

export const api = {
  startup: async () => assertStartupInfo(await invokeRaw('startup')),
  listInstallations: async (opts: { harness?: string; checkUpdates?: boolean } = {}) =>
    assertInstallationList(
      await invokeRaw('list_installations', {
        harness: opts.harness ?? null,
        checkUpdates: opts.checkUpdates ?? false,
      }),
    ),
  describeInstallation: async (target: string) =>
    assertInstallationDescription(await invokeRaw('describe_installation', { target })),
  scanFolder: async (folder: string) =>
    assertScanReport(await invokeRaw('scan_folder', { folder })),
};
