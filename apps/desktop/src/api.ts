// Typed bridge to src-tauri commands. In browser dev mode (`npm run dev`), returns a local preview
// fixture so screens can be inspected without the desktop executable.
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
    const record = list.find((item) => item.target === target) ?? list[0]!;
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

async function invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (inTauri) return tauriInvoke<T>(command, args);
  if (!import.meta.env.DEV) {
    throw { kind: 'failed', message: 'Vago runs inside its desktop window.' } satisfies CmdError;
  }
  return previewAnswer(command, args) as T;
}

export function errorText(error: unknown): string {
  if (error && typeof error === 'object' && 'message' in error) {
    return String((error as CmdError).message);
  }
  return String(error);
}

export const api = {
  startup: () => invoke<StartupInfo>('startup'),
  listInstallations: (opts: { harness?: string; checkUpdates?: boolean } = {}) =>
    invoke<InstallationList>('list_installations', {
      harness: opts.harness ?? null,
      checkUpdates: opts.checkUpdates ?? false,
    }),
  describeInstallation: (target: string) =>
    invoke<InstallationDescription>('describe_installation', { target }),
  scanFolder: (folder: string) => invoke<ScanReport>('scan_folder', { folder }),
};
