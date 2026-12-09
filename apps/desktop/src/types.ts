// Shared data shapes between the Tauri host (src-tauri) and Vago's React screens.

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

export interface JournalEntry {
  readonly id: string;
  readonly timestamp: string;
  readonly operation: string;
  readonly target: string;
  readonly outcome: 'ok' | 'refused' | 'failed' | 'interrupted';
  readonly detail: string;
}
