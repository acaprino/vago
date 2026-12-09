// Root window component for Vago on Imago's AppWindow shell.
import { useCallback, useEffect, useRef, useState } from 'react';
import { AppWindow, ScreenBoundary, useNotify, useWindow, type AppView } from '@acaprino/imago';
import { useCommand } from '@acaprino/sigrid/assemblies';
import { Note } from '@acaprino/sigrid/components';
import { Button, Cluster, Column, Icon } from '@acaprino/sigrid/primitives';
import { api, errorText } from '../api.ts';
import { HARNESS_CATALOG } from '../catalog.ts';
import {
  applyStartupError,
  applyStartupSuccess,
  findHarness,
  initialState,
  markChecking,
  selectHarness,
  toggleInspector,
} from '../state.ts';
import type { ViewId } from '../types.ts';
import { HarnessesScreen } from './harnesses.tsx';
import { HistoryScreen } from './history.tsx';
import { HarnessInspector } from './inspector.tsx';
import { SettingsDialog } from './settings.tsx';
import { Status } from './status.tsx';

const VIEWS: readonly AppView<ViewId>[] = [
  { id: 'harnesses', label: 'Harnesses', icon: 'package', command: 'Go to Harnesses' },
  { id: 'history', label: 'History', icon: 'history', command: 'Go to History' },
];

export function Vago() {
  const [state, setState] = useState(initialState);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const searchRef = useRef<HTMLInputElement>(null);
  const notify = useNotify();
  const window_ = useWindow();

  const checkCli = useCallback(async (announce = false) => {
    setState((current) => markChecking(current));
    try {
      const startup = await api.startup();
      setState((current) => applyStartupSuccess(current, startup));
      if (announce) {
        notify(`Connected to ${startup.identity.name} ${startup.identity.version}`, { id: 'vago.cli' });
      }
    } catch (error) {
      const message = errorText(error);
      setState((current) => applyStartupError(current, message));
      if (announce) {
        notify(message, { id: 'vago.cli', kind: 'error' });
      }
    }
  }, [notify]);

  useEffect(() => {
    void checkCli(false);
  }, [checkCli]);

  useEffect(() => {
    const label = VIEWS.find((item) => item.id === state.view)?.label ?? 'Harnesses';
    window_.setTitle(`${label} - Vago`);
  }, [window_, state.view]);

  useCommand({
    id: 'vago.refresh',
    label: 'Check CLI',
    group: 'Vago',
    keys: 'R',
    icon: <Icon name="refresh" />,
    when: !settingsOpen,
    run: () => checkCli(true),
  });

  useCommand({
    id: 'vago.inspector',
    label: state.inspectorOpen ? 'Hide details' : 'Show details',
    group: 'Vago',
    keys: 'I',
    icon: <Icon name="info" />,
    when: state.view === 'harnesses' && state.cliStatus !== 'error' && !settingsOpen,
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

  const selectedEntry = findHarness(HARNESS_CATALOG, state.selectedHarness);
  const cliUnavailable = state.cliStatus === 'error';

  let screen;
  if (cliUnavailable) {
    screen = (
      <Column gap="lg" pad="lg">
        <Note
          tone="error"
          title="Vago's command line is not available"
          actions={(
            <Button variant="outline" onAction={() => checkCli(true)}>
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
        selected={state.selectedHarness}
        onSelect={(id) => setState((current) => selectHarness(current, id))}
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
          <ScreenBoundary of={state.selectedHarness}>
            <HarnessInspector
              harness={selectedEntry}
              open={state.inspectorOpen}
              onOpenChange={(open) => setState((current) => toggleInspector(current, open))}
            />
          </ScreenBoundary>
        ) : undefined
      }
      actions={(
        <Cluster gap="sm" justify="end">
          <Button variant="outline" command="vago.settings">
            <Icon name="settings" />Settings
          </Button>
          <Button variant="default" command="vago.refresh" loading={state.cliStatus === 'checking'} loadingText="Checking…">
            <Icon name="refresh" />Check CLI
          </Button>
        </Cluster>
      )}
      hints={['vago.refresh', 'vago.inspector', 'vago.settings']}
    >
      {screen}
      <SettingsDialog
        open={settingsOpen}
        onOpenChange={setSettingsOpen}
        startup={state.startup}
      />
    </AppWindow>
  );
}
