// Pure desktop state helpers tested directly with Node's test runner.
import { HARNESS_CATALOG } from './catalog.ts';
import type { HarnessCatalogEntry, HarnessId, JournalEntry, StartupInfo, ViewId } from './types.ts';

export type CliStatus = 'checking' | 'ready' | 'error';

export interface AppState {
  readonly view: ViewId;
  readonly cliStatus: CliStatus;
  readonly startup: StartupInfo | null;
  readonly cliError: string | null;
  readonly selectedHarness: HarnessId | null;
  readonly inspectorOpen: boolean;
  readonly query: string;
  readonly journal: readonly JournalEntry[];
}

export function initialState(): AppState {
  return {
    view: 'harnesses',
    cliStatus: 'checking',
    startup: null,
    cliError: null,
    selectedHarness: HARNESS_CATALOG[0]?.id ?? null,
    inspectorOpen: false,
    query: '',
    journal: [],
  };
}

export function markChecking(state: AppState): AppState {
  return { ...state, cliStatus: 'checking', cliError: null };
}

export function applyStartupSuccess(state: AppState, startup: StartupInfo): AppState {
  return {
    ...state,
    cliStatus: 'ready',
    startup,
    cliError: null,
  };
}

export function applyStartupError(state: AppState, message: string): AppState {
  return {
    ...state,
    cliStatus: 'error',
    cliError: message,
  };
}

export function selectHarness(state: AppState, id: HarnessId): AppState {
  return {
    ...state,
    selectedHarness: id,
    inspectorOpen: true,
  };
}

export function toggleInspector(state: AppState, open?: boolean): AppState {
  const next = open ?? !state.inspectorOpen;
  return {
    ...state,
    inspectorOpen: next,
    selectedHarness: next ? (state.selectedHarness ?? HARNESS_CATALOG[0]?.id ?? null) : state.selectedHarness,
  };
}

export function filterHarnesses(
  catalog: readonly HarnessCatalogEntry[],
  query: string,
): readonly HarnessCatalogEntry[] {
  const needle = query.trim().toLowerCase();
  if (!needle) return catalog;
  return catalog.filter(
    (entry) =>
      entry.display.toLowerCase().includes(needle)
      || entry.id.toLowerCase().includes(needle)
      || entry.command.toLowerCase().includes(needle),
  );
}

export function findHarness(
  catalog: readonly HarnessCatalogEntry[],
  id: HarnessId | null,
): HarnessCatalogEntry | null {
  if (!id) return null;
  return catalog.find((entry) => entry.id === id) ?? null;
}

export const ZOOM_OPTIONS: readonly { readonly value: string; readonly label: string }[] = [
  { value: '0.8', label: '80%' },
  { value: '0.9', label: '90%' },
  { value: '1', label: '100%' },
  { value: '1.1', label: '110%' },
  { value: '1.2', label: '120%' },
  { value: '1.5', label: '150%' },
];

export function nearestZoomValue(zoom: number): string {
  const rounded = Math.round(zoom * 10) / 10;
  const exact = ZOOM_OPTIONS.find((item) => Number(item.value) === rounded);
  return exact ? exact.value : '1';
}

export function statusSummary(state: AppState): {
  readonly tone: 'info' | 'danger' | 'success';
  readonly badge: string;
  readonly message: string;
  readonly meta: string;
} {
  if (state.cliStatus === 'checking') {
    return {
      tone: 'info',
      badge: 'Checking',
      message: 'Checking the vago command line…',
      meta: `${HARNESS_CATALOG.length} harnesses in catalog`,
    };
  }
  if (state.cliStatus === 'error') {
    return {
      tone: 'danger',
      badge: 'CLI unavailable',
      message: state.cliError ?? 'Could not reach vago --identity.',
      meta: `${HARNESS_CATALOG.length} harnesses in catalog`,
    };
  }
  const version = state.startup?.identity.version ?? '—';
  return {
    tone: 'success',
    badge: 'Ready',
    message: `Connected to vago ${version} · harness discovery lands in phase 3`,
    meta: `${HARNESS_CATALOG.length} harnesses · ${state.journal.length} journal entries`,
  };
}
