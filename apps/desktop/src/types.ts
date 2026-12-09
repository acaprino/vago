// Shared data shapes between the Tauri host (src-tauri), `vago --json` outputs and Vago's React screens.

export type ViewId = 'harnesses' | 'history';

export type HarnessId =
  | 'claude_code'
  | 'codex'
  | 'opencode'
  | 'pi'
  | 'hermes'
  | 'deepseek_harness'
  | 'antigravity';

export interface CliIdentity {
  readonly name: string;
  readonly version: string;
  readonly target: string;
}

export interface StartupInfo {
  readonly cli_path: string;
  readonly identity: CliIdentity;
}

export interface CmdError {
  readonly kind: 'not_found' | 'refused' | 'failed';
  readonly message: string;
  readonly exit_code?: number;
}

export interface HarnessCatalogEntry {
  readonly id: HarnessId;
  readonly display: string;
  readonly command: string;
  readonly methods: readonly string[];
  readonly portablePlan: string;
  readonly homeSummary: string;
}

export interface ExecutableRef {
  readonly path: string;
}

export interface HomeConflict {
  readonly source: string;
  readonly path: string;
}

export interface ResolvedHome {
  readonly path: string | null;
  readonly source: string;
  readonly conflicts: readonly HomeConflict[];
  readonly unreadable_sources?: readonly string[];
  readonly exists: boolean;
  readonly size_bytes: number;
  readonly size_approximate?: boolean;
  readonly login_present: boolean;
  readonly login_note?: string | null;
}

export interface ResolvedConfig {
  readonly path: string | null;
  readonly source: string;
  readonly default: boolean;
}

export interface InstallationRecord {
  readonly target: string;
  readonly harness: string;
  readonly display: string;
  readonly kind: 'system' | 'portable';
  readonly bundled: boolean;
  readonly method: string;
  readonly name: string;
  readonly folder: string | null;
  readonly executable: ExecutableRef | null;
  readonly version: string | null;
  readonly latest_version?: string | null;
  readonly home: ResolvedHome;
  readonly config: ResolvedConfig | null;
  readonly active: boolean;
  readonly status: string;
  readonly origin: string;
  readonly moved: boolean;
  readonly old_location?: string | null;
  readonly interrupted_operation?: string | null;
  readonly marker_error?: string | null;
}

export interface InstallationList {
  readonly schema: string;
  readonly installations: readonly InstallationRecord[];
  readonly warnings?: readonly string[];
  readonly update_errors?: Readonly<Record<string, string>>;
}

export interface HomePart {
  readonly path: string;
  readonly kind: string;
  readonly disposable: boolean;
  readonly verified: boolean;
  readonly exists: boolean;
  readonly size_bytes: number;
  readonly size_approximate?: boolean;
}

export interface CoTenant {
  readonly name: string;
  readonly present: boolean;
  readonly impact: string;
  readonly size_bytes?: number | null;
}

export interface ServiceStatus {
  readonly name: string;
  readonly running: boolean;
  readonly pid?: number | null;
  readonly stop_command?: string | null;
}

export interface HomeInspection {
  readonly parts: readonly HomePart[];
  readonly credential_overrides: readonly string[];
  readonly co_tenants: readonly CoTenant[];
  readonly services: readonly ServiceStatus[];
  readonly outside_writes: readonly string[];
  readonly hermes_profiles?: readonly string[];
  readonly hermes_active_profile?: string | null;
}

export interface InstallationDescription {
  readonly schema: string;
  readonly installation: InstallationRecord;
  readonly inspection: HomeInspection;
  readonly versions_kept?: readonly string[];
  readonly moved_recovery?: string | null;
  readonly sharing_home_with?: readonly string[];
}

export interface ScannedPortable {
  readonly origin: string;
  readonly harness: string;
  readonly name: string;
  readonly folder: string;
  readonly home: string;
  readonly version: string | null;
  readonly moved: boolean;
}

export interface ScanReport {
  readonly schema: string;
  readonly scanned_folders: readonly string[];
  readonly found: readonly ScannedPortable[];
  readonly added: number;
  readonly registry_path: string | null;
  readonly warnings?: readonly string[];
}

export interface JournalEntry {
  readonly id: string;
  readonly timestamp: string;
  readonly operation: string;
  readonly target: string;
  readonly outcome: 'ok' | 'refused' | 'failed' | 'interrupted';
  readonly detail: string;
}
