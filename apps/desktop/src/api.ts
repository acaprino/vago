// Typed bridge to src-tauri commands. In browser dev mode (`npm run dev`), returns a local stub
// so screens can be inspected without the desktop executable.
import { invoke as tauriInvoke } from '@tauri-apps/api/core';
import type { CmdError, StartupInfo } from './types.ts';

export const inTauri = typeof (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ !== 'undefined';

async function invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (inTauri) return tauriInvoke<T>(command, args);
  if (!import.meta.env.DEV) {
    throw { kind: 'failed', message: 'Vago runs inside its desktop window.' } satisfies CmdError;
  }
  if (command === 'startup') {
    return {
      cli_path: 'vago (browser preview)',
      identity: { name: 'vago', version: '0.1.0', target: 'browser-dev' },
    } as T;
  }
  throw { kind: 'failed', message: `Unknown desktop command: ${command}` } satisfies CmdError;
}

export function errorText(error: unknown): string {
  if (error && typeof error === 'object' && 'message' in error) {
    return String((error as CmdError).message);
  }
  return String(error);
}

export const api = {
  startup: () => invoke<StartupInfo>('startup'),
};
