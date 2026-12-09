// Pure desktop state and formatting helpers tested directly with Node's test runner.
import { HARNESS_CATALOG } from './catalog.ts';
import type {
  HarnessCatalogEntry,
  HarnessId,
  InstallationDescription,
  InstallationList,
  InstallationRecord,
  JournalEntry,
  StartupInfo,
  ViewId,
} from './types.ts';

export type CliStatus = 'checking' | 'ready' | 'error';
export type LoadStatus = 'idle' | 'loading' | 'ready' | 'error';

export interface AppState {
  readonly view: ViewId;
  readonly cliStatus: CliStatus;
  readonly startup: StartupInfo | null;
  readonly cliError: string | null;
  readonly listStatus: LoadStatus;
  readonly listError: string | null;
  readonly checkingUpdates: boolean;
  readonly installations: readonly InstallationRecord[];
  readonly selectedTarget: string | null;
  readonly inspectorOpen: boolean;
  readonly describeStatus: LoadStatus;
  readonly describeError: string | null;
  readonly description: InstallationDescription | null;
  readonly query: string;
  readonly journal: readonly JournalEntry[];
}

export interface HarnessGroup {
  readonly id: HarnessId;
  readonly display: string;
  readonly command: string;
  readonly homeSummary: string;
  readonly portablePlan: string;
  readonly records: readonly InstallationRecord[];
  readonly installedCount: number;
  readonly portableCount: number;
  readonly activeVersion: string | null;
  readonly latestVersion: string | null;
  readonly hasUpdate: boolean;
  readonly hasAttention: boolean;
}

export function initialState(): AppState {
  return {
    view: 'harnesses',
    cliStatus: 'checking',
    startup: null,
    cliError: null,
    listStatus: 'idle',
    listError: null,
    checkingUpdates: false,
    installations: [],
    selectedTarget: null,
    inspectorOpen: false,
    describeStatus: 'idle',
    describeError: null,
    description: null,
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

export function markListLoading(state: AppState, checkingUpdates = false): AppState {
  return {
    ...state,
    listStatus: 'loading',
    listError: null,
    checkingUpdates,
  };
}

export function applyListSuccess(state: AppState, list: InstallationList): AppState {
  const installations = list.installations;
  const stillExists = state.selectedTarget !== null
    && installations.some((item) => item.target === state.selectedTarget);
  const fallback = installations.find((item) => item.status !== 'not_found')?.target
    ?? installations[0]?.target
    ?? null;
  const nextTarget = stillExists ? state.selectedTarget : fallback;
  const targetChanged = nextTarget !== state.selectedTarget;
  return {
    ...state,
    listStatus: 'ready',
    listError: null,
    checkingUpdates: false,
    installations,
    selectedTarget: nextTarget,
    description: targetChanged ? null : state.description,
    describeStatus: targetChanged ? 'idle' : state.describeStatus,
    describeError: targetChanged ? null : state.describeError,
  };
}

export function applyListError(state: AppState, message: string): AppState {
  return {
    ...state,
    listStatus: 'error',
    listError: message,
    checkingUpdates: false,
  };
}

export function selectTarget(state: AppState, target: string): AppState {
  const changed = state.selectedTarget !== target;
  return {
    ...state,
    selectedTarget: target,
    inspectorOpen: true,
    description: changed ? null : state.description,
    describeStatus: changed ? 'loading' : state.describeStatus,
    describeError: changed ? null : state.describeError,
  };
}

export function markDescribeLoading(state: AppState): AppState {
  return {
    ...state,
    describeStatus: 'loading',
    describeError: null,
  };
}

export function applyDescribeSuccess(state: AppState, description: InstallationDescription): AppState {
  if (state.selectedTarget !== description.installation.target) {
    return state;
  }
  return {
    ...state,
    describeStatus: 'ready',
    describeError: null,
    description,
  };
}

export function applyDescribeError(state: AppState, target: string, message: string): AppState {
  if (state.selectedTarget !== target) {
    return state;
  }
  return {
    ...state,
    describeStatus: 'error',
    describeError: message,
  };
}

export function toggleInspector(state: AppState, open?: boolean): AppState {
  const next = open ?? !state.inspectorOpen;
  const fallback = state.selectedTarget
    ?? state.installations.find((item) => item.status !== 'not_found')?.target
    ?? state.installations[0]?.target
    ?? null;
  return {
    ...state,
    inspectorOpen: next,
    selectedTarget: next ? fallback : state.selectedTarget,
  };
}

export function isInstalled(record: InstallationRecord): boolean {
  return record.status !== 'not_found' && record.status !== 'missing';
}

export function hasUpdateAvailable(record: InstallationRecord): boolean {
  return Boolean(
    record.version
    && record.latest_version
    && record.version !== record.latest_version,
  );
}

export function needsAttention(record: InstallationRecord): boolean {
  return (
    record.status === 'broken'
    || record.status === 'missing'
    || record.moved
    || Boolean(record.interrupted_operation)
    || record.home.conflicts.length > 0
  );
}

export function findRecord(
  installations: readonly InstallationRecord[],
  target: string | null,
): InstallationRecord | null {
  if (!target) return null;
  return installations.find((item) => item.target === target) ?? null;
}

function recordMatches(record: InstallationRecord, needle: string): boolean {
  const fields = [
    record.name,
    record.target,
    record.harness,
    record.display,
    record.kind,
    record.method,
    record.status,
    record.origin,
    record.version ?? '',
    record.latest_version ?? '',
    record.folder ?? '',
    record.executable?.path ?? '',
    record.home.path ?? '',
  ];
  return fields.some((field) => field.toLowerCase().includes(needle));
}

export function groupInstallations(
  catalog: readonly HarnessCatalogEntry[],
  installations: readonly InstallationRecord[],
  query: string,
): readonly HarnessGroup[] {
  const needle = query.trim().toLowerCase();
  const byHarness = new Map<string, InstallationRecord[]>();
  for (const record of installations) {
    const bucket = byHarness.get(record.harness);
    if (bucket) {
      bucket.push(record);
    } else {
      byHarness.set(record.harness, [record]);
    }
  }

  const groups: HarnessGroup[] = [];
  for (const entry of catalog) {
    const allRecords = byHarness.get(entry.id) ?? [];
    const entryMatch = !needle
      || entry.display.toLowerCase().includes(needle)
      || entry.id.toLowerCase().includes(needle)
      || entry.command.toLowerCase().includes(needle);
    const records = entryMatch
      ? allRecords
      : allRecords.filter((record) => recordMatches(record, needle));
    if (needle && !entryMatch && records.length === 0) continue;

    const installed = records.filter(isInstalled);
    const active = records.find((item) => item.active && item.version)
      ?? installed.find((item) => item.version)
      ?? null;
    const withLatest = records.find((item) => Boolean(item.latest_version)) ?? null;
    const hasUpdate = records.some(hasUpdateAvailable);
    const hasAttention = records.some(needsAttention);
    const portableCount = records.filter((item) => item.kind === 'portable').length;

    groups.push({
      id: entry.id,
      display: entry.display,
      command: entry.command,
      homeSummary: entry.homeSummary,
      portablePlan: entry.portablePlan,
      records,
      installedCount: installed.length,
      portableCount,
      activeVersion: active?.version ?? null,
      latestVersion: withLatest?.latest_version ?? null,
      hasUpdate,
      hasAttention,
    });
  }
  return groups;
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  const kb = 1024;
  const mb = kb * 1024;
  const gb = mb * 1024;
  if (bytes >= gb) return `${(bytes / gb).toFixed(1)} GB`;
  if (bytes >= mb) return `${(bytes / mb).toFixed(1)} MB`;
  if (bytes >= kb) return `${(bytes / kb).toFixed(1)} KB`;
  return `${Math.round(bytes)} B`;
}

export const ZOOM_OPTIONS: { value: string; label: string }[] = [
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
  if (state.listStatus === 'loading' && state.installations.length === 0) {
    return {
      tone: 'info',
      badge: 'Discovering',
      message: 'Scanning system paths and registered portable copies…',
      meta: `vago ${state.startup?.identity.version ?? '—'}`,
    };
  }
  if (state.listStatus === 'error') {
    return {
      tone: 'danger',
      badge: 'Discovery failed',
      message: state.listError ?? 'Could not list harness installations.',
      meta: `vago ${state.startup?.identity.version ?? '—'}`,
    };
  }
  const version = state.startup?.identity.version ?? '—';
  const installedRecords = state.installations.filter(isInstalled);
  const foundHarnesses = new Set(installedRecords.map((item) => item.harness)).size;
  const portableCount = state.installations.filter((item) => item.kind === 'portable').length;
  const updatesCount = state.installations.filter(hasUpdateAvailable).length;

  if (state.checkingUpdates) {
    return {
      tone: 'info',
      badge: 'Checking updates',
      message: `Checking upstream release feeds via vago ${version}…`,
      meta: `${foundHarnesses} of ${HARNESS_CATALOG.length} harnesses found`,
    };
  }

  const updateNote = updatesCount > 0
    ? ` · ${updatesCount} update${updatesCount === 1 ? '' : 's'} available`
    : '';
  const portableNote = portableCount > 0 ? ` · ${portableCount} portable` : '';
  return {
    tone: 'success',
    badge: 'Ready',
    message: `vago ${version} · ${foundHarnesses} of ${HARNESS_CATALOG.length} harnesses found${updateNote}`,
    meta: `${installedRecords.length} installed${portableNote}`,
  };
}
