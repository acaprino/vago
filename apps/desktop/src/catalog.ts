// The seven coding-agent harnesses managed by Vago (docs/superpowers/specs/2026-12-08-harness-app-design.md).
import type { HarnessCatalogEntry } from './types.ts';

export const HARNESS_CATALOG: readonly HarnessCatalogEntry[] = [
  {
    id: 'claude_code',
    display: 'Claude Code',
    command: 'claude',
    methods: ['native installer', 'npm', 'WinGet', 'Homebrew'],
    portablePlan: 'Phase 5 (behind live gate)',
    homeSummary: '~/.claude and ~/.claude.json',
  },
  {
    id: 'codex',
    display: 'Codex CLI',
    command: 'codex',
    methods: ['standalone script', 'npm', 'Homebrew'],
    portablePlan: 'Phase 5 (only if self-update gate passes)',
    homeSummary: '~/.codex (shared with Codex desktop app)',
  },
  {
    id: 'opencode',
    display: 'OpenCode',
    command: 'opencode',
    methods: ['npm', 'vendor script', 'Homebrew'],
    portablePlan: 'Phase 7',
    homeSummary: 'XDG data, config, state and cache opencode folders',
  },
  {
    id: 'pi',
    display: 'Pi',
    command: 'pi',
    methods: ['managed installer', 'npm'],
    portablePlan: 'Phase 7 (with bundled Node 22.19+)',
    homeSummary: '~/.pi/agent',
  },
  {
    id: 'hermes',
    display: 'Hermes Agent',
    command: 'hermes',
    methods: ['vendor script'],
    portablePlan: 'Later (Windows recipe pending)',
    homeSummary: '~/.hermes and named profiles',
  },
  {
    id: 'deepseek_harness',
    display: 'DeepSeek Harness',
    command: 'dsh',
    methods: ['npm'],
    portablePlan: 'Phase 7 (with bundled Node 24.9+)',
    homeSummary: '~/.dsh (shared with desktop app)',
  },
  {
    id: 'antigravity',
    display: 'Antigravity CLI',
    command: 'agy',
    methods: ['vendor script', 'WinGet'],
    portablePlan: 'Later (keyring login stays shared)',
    homeSummary: '~/.gemini/antigravity-cli',
  },
];
