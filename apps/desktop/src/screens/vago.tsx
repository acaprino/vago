// Root window component for Vago on Imago's AppWindow shell, wired to live `vago` CLI commands.
import { useCallback, useEffect, useRef, useState } from 'react';
import { AppWindow, ScreenBoundary, useNotify, useWindow, type AppView } from '@acaprino/imago';
import { useCommand } from '@acaprino/sigrid/assemblies';
import { Note } from '@acaprino/sigrid/components';
import { Button, Cluster, Column, Icon } from '@acaprino/sigrid/primitives';
import { api, errorText } from '../api.ts';
import {
  applyDescribeError,
  applyDescribeSuccess,
  applyListError,
  applyListSuccess,
  applyStartupError,
  applyStartupSuccess,
  findRecord,
  hasUpdateAvailable,
  initialState,
  markChecking,
  markDescribeLoading,
  markListLoading,
  selectTarget,
  toggleInspector,
} from '../state.ts';
import type { ScanReport, ViewId } from '../types.ts';
import { HarnessesScreen } from './harnesses.tsx';
import { HistoryScreen } from './history.tsx';
import { HarnessInspector } from './inspector.tsx';
import { ScanDialog } from './scan.tsx';
import { SettingsDialog } from './settings.tsx';
import { Status } from './status.tsx';

const VIEWS: readonly AppView<ViewId>[] = [
  { id: 'harnesses', label: 'Harnesses', icon: 'package', command: 'Go to Harnesses' },
  { id: 'history', label: 'History', icon: 'history', command: 'Go to History' },
];

export function Vago() {
  const [state, setState] = useState(initialState);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [scanOpen, setScanOpen] = useState(false);
  const searchRef = useRef<HTMLInputElement>(null);
  const listSeqRef = useRef(0);
  const describeSeqRef = useRef(0);
  const notify = useNotify();
  const window_ = useWindow();

  const loadInstallations = useCallback(async (opts: {
    checkUpdates?: boolean;
    announce?: boolean;
    invalidateDescription?: boolean;
  } = {}) => {
    const checkUpdates = opts.checkUpdates ?? false;
    const seq = ++listSeqRef.current;
    setState((current) => markListLoading(current, checkUpdates));
    try {
      const list = await api.listInstallations({ checkUpdates });
      if (seq !== listSeqRef.current) return;
      setState((current) => applyListSuccess(current, list, opts.invalidateDescription ?? false));
      if (opts.announce) {
        if (checkUpdates) {
          const updates = list.installations.filter(hasUpdateAvailable).length;
          const failedFeeds = Object.keys(list.update_errors ?? {}).length;
          if (failedFeeds > 0) {
            const summary = updates > 0
              ? `${updates} update${updates === 1 ? '' : 's'} available, but ${failedFeeds} feed${failedFeeds === 1 ? '' : 's'} failed`
              : `Could not check updates for ${failedFeeds} harness${failedFeeds === 1 ? '' : 'es'}`;
            notify(summary, { id: 'vago.updates', kind: 'error' });
          } else {
            notify(
              updates > 0
                ? `${updates} update${updates === 1 ? '' : 's'} available`
                : 'All discovered harnesses are up to date',
              { id: 'vago.updates' },
            );
          }
        } else {
          notify(`Refreshed ${list.installations.length} installation entries`, { id: 'vago.list' });
        }
      }
    } catch (error) {
      if (seq !== listSeqRef.current) return;
      const message = errorText(error);
      setState((current) => applyListError(current, message));
      if (opts.announce) {
        notify(message, { id: 'vago.list', kind: 'error' });
      }
    }
  }, [notify]);

  const loadDescription = useCallback(async (target: string) => {
    const seq = ++describeSeqRef.current;
    setState((current) => markDescribeLoading(current));
    try {
      const description = await api.describeInstallation(target);
      if (seq !== describeSeqRef.current) return;
      setState((current) => applyDescribeSuccess(current, description));
    } catch (error) {
      if (seq !== describeSeqRef.current) return;
      setState((current) => applyDescribeError(current, target, errorText(error)));
    }
  }, []);

  const refreshAll = useCallback(async (announce = false) => {
    // Invalidate any earlier in-flight list/describe calls before checking CLI identity.
    const seq = ++listSeqRef.current;
    describeSeqRef.current += 1;
    setState((current) => markChecking(current));
    try {
      const startup = await api.startup();
      if (seq !== listSeqRef.current) return;
      setState((current) => applyStartupSuccess(current, startup));
      await loadInstallations({
        checkUpdates: false,
        announce,
        invalidateDescription: true,
      });
    } catch (error) {
      if (seq !== listSeqRef.current) return;
      const message = errorText(error);
      setState((current) => applyStartupError(current, message));
      if (announce) {
        notify(message, { id: 'vago.cli', kind: 'error' });
      }
    }
  }, [loadInstallations, notify]);

  useEffect(() => {
    void refreshAll(false);
  }, [refreshAll]);

  useEffect(() => {
    if (
      state.cliStatus !== 'ready'
      || !state.inspectorOpen
      || !state.selectedTarget
      || state.description?.installation.target === state.selectedTarget
    ) {
      return;
    }
    void loadDescription(state.selectedTarget);
  }, [
    state.cliStatus,
    state.inspectorOpen,
    state.selectedTarget,
    state.description?.installation.target,
    loadDescription,
  ]);

  useEffect(() => {
    const label = VIEWS.find((item) => item.id === state.view)?.label ?? 'Harnesses';
    window_.setTitle(`${label} - Vago`);
  }, [window_, state.view]);

  const dialogOpen = settingsOpen || scanOpen;
  const cliUnavailable = state.cliStatus === 'error';
  const busy = state.cliStatus === 'checking' || state.listStatus === 'loading';

  useCommand({
    id: 'vago.refresh',
    label: 'Refresh installations',
    group: 'Vago',
    keys: 'R',
    icon: <Icon name="refresh" />,
    when: !dialogOpen,
    run: () => refreshAll(true),
  });

  useCommand({
    id: 'vago.checkUpdates',
    label: 'Check for updates',
    group: 'Vago',
    keys: 'U',
    icon: <Icon name="download" />,
    when: state.cliStatus === 'ready' && !dialogOpen,
    run: () => loadInstallations({ checkUpdates: true, announce: true }),
  });

  useCommand({
    id: 'vago.scan',
    label: 'Scan folder for portable copies',
    group: 'Vago',
    keys: 'Shift+S',
    icon: <Icon name="folder" />,
    when: state.cliStatus === 'ready' && !dialogOpen,
    run: () => setScanOpen(true),
  });

  useCommand({
    id: 'vago.inspector',
    label: state.inspectorOpen ? 'Hide details' : 'Show details',
    group: 'Vago',
    keys: 'I',
    icon: <Icon name="info" />,
    when: state.view === 'harnesses' && !cliUnavailable && !dialogOpen,
    run: () => setState((current) => toggleInspector(current)),
  });

  useCommand({
    id: 'vago.settings',
    label: 'Settings',
    group: 'Vago',
    keys: 'Ctrl+,',
    icon: <Icon name="settings" />,
    run: () => setSettingsOpen(true),
  });

  const selectedRecord = findRecord(state.installations, state.selectedTarget);

  const handleScanned = useCallback((report: ScanReport) => {
    if (report.found.length > 0) {
      notify(
        `Registered ${report.added} of ${report.found.length} scanned portable cop${report.found.length === 1 ? 'y' : 'ies'}`,
        { id: 'vago.scan' },
      );
      void loadInstallations({ checkUpdates: false, announce: false, invalidateDescription: true });
    }
  }, [loadInstallations, notify]);

  let screen;
  if (cliUnavailable) {
    screen = (
      <Column gap="lg" pad="lg">
        <Note
          tone="error"
          title="Vago's command line is not available"
          actions={(
            <Button variant="outline" onAction={() => refreshAll(true)}>
              <Icon name="refresh" />Retry
            </Button>
          )}
        >
          {state.cliError}
        </Note>
      </Column>
    );
  } else if (state.view === 'harnesses') {
    screen = (
      <HarnessesScreen
        searchRef={searchRef}
        query={state.query}
        onQueryChange={(next) => setState((current) => ({ ...current, query: next }))}
        installations={state.installations}
        listStatus={state.listStatus}
        listError={state.listError}
        listWarnings={state.listWarnings}
        updateErrors={state.updateErrors}
        checkingUpdates={state.checkingUpdates}
        selectedTarget={state.selectedTarget}
        onSelect={(target) => setState((current) => selectTarget(current, target))}
        onRetry={() => loadInstallations({ checkUpdates: false, announce: false })}
        startup={state.startup}
      />
    );
  } else {
    screen = (
      <HistoryScreen
        entries={state.journal}
        onGoToHarnesses={() => setState((current) => ({ ...current, view: 'harnesses' }))}
      />
    );
  }

  return (
    <AppWindow
      views={VIEWS}
      view={state.view}
      onView={(next) => setState((current) => ({ ...current, view: next }))}
      search={state.view === 'harnesses' && !cliUnavailable ? () => searchRef.current?.focus() : null}
      status={<Status state={state} />}
      inspector={
        !cliUnavailable && state.view === 'harnesses' ? (
          <ScreenBoundary of={state.selectedTarget}>
            <HarnessInspector
              record={selectedRecord}
              description={state.description}
              describeStatus={state.describeStatus}
              describeError={state.describeError}
              open={state.inspectorOpen}
              onOpenChange={(open) => setState((current) => toggleInspector(current, open))}
              onRefreshDescription={async () => {
                if (state.selectedTarget) {
                  await loadDescription(state.selectedTarget);
                }
              }}
            />
          </ScreenBoundary>
        ) : undefined
      }
      actions={(
        <Cluster gap="sm" justify="end">
          <Button variant="outline" command="vago.settings">
            <Icon name="settings" />Settings
          </Button>
          <Button variant="default" command="vago.refresh" loading={busy} loadingText="Refreshing…">
            <Icon name="refresh" />Refresh
          </Button>
        </Cluster>
      )}
      hints={['vago.refresh', 'vago.checkUpdates', 'vago.scan', 'vago.inspector']}
    >
      {screen}
      <ScanDialog
        open={scanOpen}
        onOpenChange={setScanOpen}
        onScanned={handleScanned}
      />
      <SettingsDialog
        open={settingsOpen}
        onOpenChange={setSettingsOpen}
        startup={state.startup}
      />
    </AppWindow>
  );
}
