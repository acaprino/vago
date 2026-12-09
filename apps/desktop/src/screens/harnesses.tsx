// Harnesses view: one Sigrid Card per harness with an ItemList of live discovered copies.
import type { RefObject } from 'react';
import { Empty, ItemList, ItemRow, Note, type ItemFact } from '@acaprino/sigrid/components';
import { Panel } from '@acaprino/sigrid/layout';
import {
  Badge,
  Button,
  Card,
  Cluster,
  Column,
  Grid,
  Icon,
  Input,
  Loading,
  Skeleton,
  Text,
  type BadgeTone,
} from '@acaprino/sigrid/primitives';
import { HARNESS_CATALOG } from '../catalog.ts';
import {
  formatSize,
  groupInstallations,
  hasUpdateAvailable,
  isInstalled,
  type HarnessGroup,
  type LoadStatus,
} from '../state.ts';
import type { InstallationRecord, StartupInfo } from '../types.ts';

interface HarnessesScreenProps {
  readonly searchRef: RefObject<HTMLInputElement | null>;
  readonly query: string;
  readonly onQueryChange: (next: string) => void;
  readonly installations: readonly InstallationRecord[];
  readonly listStatus: LoadStatus;
  readonly listError: string | null;
  readonly listWarnings: readonly string[];
  readonly updateErrors: Readonly<Record<string, string>>;
  readonly checkingUpdates: boolean;
  readonly selectedTarget: string | null;
  readonly onSelect: (target: string) => void;
  readonly onRetry: () => Promise<void>;
  readonly startup: StartupInfo | null;
}

const SKELETON_SLOTS = ['slot-a', 'slot-b', 'slot-c'] as const;

function statusBadge(record: InstallationRecord): { label: string; tone?: BadgeTone } {
  switch (record.status) {
    case 'ok':
      return { label: record.active ? 'Active' : 'Installed', tone: 'success' };
    case 'running':
      return { label: 'Running', tone: 'spot' };
    case 'shadowed':
      return { label: 'Shadowed', tone: 'warning' };
    case 'broken':
      return { label: 'Broken', tone: 'danger' };
    case 'missing':
      return { label: 'Missing', tone: 'danger' };
    case 'not_found':
      return { label: 'Not found' };
    default:
      return { label: record.status };
  }
}

function rowTitle(record: InstallationRecord): string {
  if (record.status === 'not_found') return 'Not installed on system';
  if (record.bundled) return 'Bundled copy (VS Code)';
  if (record.kind === 'portable') return record.name;
  if (record.method === 'unknown') return 'System copy (method unknown)';
  return `System copy (${record.method})`;
}

function rowFacts(record: InstallationRecord): readonly ItemFact[] {
  const facts: ItemFact[] = [];
  if (record.status === 'not_found') {
    if (record.home.exists) {
      facts.push({ text: 'Home folder exists' });
    }
    if (record.home.conflicts.length > 0) {
      facts.push({ text: 'Home conflict', tone: 'strong' });
    }
    return facts;
  }

  if (record.version) {
    facts.push({ text: `v${record.version}`, numeric: true, tone: 'strong' });
  } else {
    facts.push({ text: 'Version unknown' });
  }

  if (hasUpdateAvailable(record) && record.latest_version) {
    facts.push({ text: `latest ${record.latest_version}`, numeric: true, tone: 'accent' });
  }

  if (record.origin === 'mukade_sandbox') {
    facts.push({ text: 'Mukade sandbox' });
  } else if (record.kind === 'portable') {
    facts.push({ text: 'Portable' });
  } else if (record.bundled) {
    facts.push({ text: 'Unmanaged' });
  }

  if (record.marker_error) {
    facts.push({ text: 'Broken marker', tone: 'strong' });
  } else if (record.moved) {
    facts.push({ text: 'Moved folder', tone: 'strong' });
  } else if (record.interrupted_operation) {
    facts.push({ text: 'Interrupted lock', tone: 'strong' });
  } else if (record.home.conflicts.length > 0) {
    facts.push({ text: 'Home conflict', tone: 'strong' });
  }

  return facts;
}

function groupBadge(group: HarnessGroup) {
  if (group.hasAttention) {
    return <Badge tone="warning">Attention</Badge>;
  }
  if (group.hasUpdate && group.latestVersion) {
    return <Badge tone="spot">Update {group.latestVersion}</Badge>;
  }
  if (group.activeVersion) {
    return <Badge tone="success">{group.activeVersion}</Badge>;
  }
  if (group.installedCount > 0) {
    return <Badge tone="info">{group.installedCount} found</Badge>;
  }
  return <Badge variant="secondary">Not installed</Badge>;
}

function HarnessCard({
  group,
  selectedTarget,
  onSelect,
}: {
  group: HarnessGroup;
  selectedTarget: string | null;
  onSelect: (target: string) => void;
}) {
  return (
    <Card
      as="section"
      aria-label={group.display}
      title={group.display}
      description={group.homeSummary}
      end={groupBadge(group)}
    >
      {group.records.length === 0 ? (
        <Text variant="muted">No installation data loaded.</Text>
      ) : (
        <ItemList aria-label={`${group.display} installations`}>
          {group.records.map((record) => {
            const badge = statusBadge(record);
            const location = record.executable?.path
              ?? record.folder
              ?? record.home.path
              ?? group.homeSummary;
            return (
              <ItemRow
                key={record.target}
                title={rowTitle(record)}
                description={location}
                facts={rowFacts(record)}
                meta={record.home.exists ? formatSize(record.home.size_bytes, record.home.size_approximate) : undefined}
                end={
                  badge.tone
                    ? <Badge tone={badge.tone}>{badge.label}</Badge>
                    : <Badge variant="secondary">{badge.label}</Badge>
                }
                current={selectedTarget === record.target}
                onClick={() => onSelect(record.target)}
              />
            );
          })}
        </ItemList>
      )}
    </Card>
  );
}

export function HarnessesScreen({
  searchRef,
  query,
  onQueryChange,
  installations,
  listStatus,
  listError,
  listWarnings,
  updateErrors,
  checkingUpdates,
  selectedTarget,
  onSelect,
  onRetry,
  startup,
}: HarnessesScreenProps) {
  const groups = groupInstallations(HARNESS_CATALOG, installations, query);
  const installedRecords = installations.filter(isInstalled);
  const foundHarnesses = new Set(installedRecords.map((item) => item.harness)).size;
  const portableCount = installations.filter((item) => item.kind === 'portable').length;
  const warningItems: string[] = [
    ...listWarnings,
    ...Object.entries(updateErrors).map(([harness, err]) => `Update feed (${harness}): ${err}`),
  ];

  let subtitle: string;
  if (listStatus === 'loading' && installations.length === 0) {
    subtitle = 'Discovering installations…';
  } else if (query.trim()) {
    subtitle = `${groups.length} harness group${groups.length === 1 ? '' : 's'} matching "${query.trim()}"`;
  } else {
    const portablePart = portableCount > 0 ? ` · ${portableCount} portable` : '';
    const cliPart = startup ? ` · CLI ${startup.identity.version}` : '';
    subtitle = `${foundHarnesses} of ${HARNESS_CATALOG.length} harnesses found${portablePart}${cliPart}`;
  }

  return (
    <Panel
      title="Harnesses"
      subtitle={subtitle}
      tools={(
        <Cluster gap="sm">
          <Input
            ref={searchRef}
            short="md"
            aria-label="Filter harnesses and copies"
            placeholder="Filter by harness, method or path"
            autoComplete="off"
            spellCheck={false}
            value={query}
            onChange={(event) => onQueryChange(event.target.value)}
          />
          {query ? (
            <Button variant="ghost" size="sm" onClick={() => onQueryChange('')}>
              Clear
            </Button>
          ) : null}
          <Button
            variant="outline"
            size="sm"
            command="vago.checkUpdates"
            loading={checkingUpdates}
            loadingText="Checking…"
          >
            <Icon name="download" />Check updates
          </Button>
          <Button variant="outline" size="sm" command="vago.scan">
            <Icon name="folder" />Scan folder…
          </Button>
        </Cluster>
      )}
    >
      {listStatus === 'error' ? (
        <Column gap="lg" pad="lg">
          <Note
            tone="error"
            title="Could not discover harness installations"
            actions={(
              <Button variant="outline" onAction={onRetry}>
                <Icon name="refresh" />Retry
              </Button>
            )}
          >
            {listError}
          </Note>
        </Column>
      ) : listStatus === 'loading' && installations.length === 0 ? (
        <Column gap="lg" pad="lg">
          <Loading label="Discovering harness installations">
            <Grid min="lg" gap="lg">
              {SKELETON_SLOTS.map((slot) => (
                <Card key={slot} pad="lg" gap="md">
                  <Skeleton width="45%" height={16} />
                  <Skeleton line width="75%" />
                  <Skeleton line width="90%" />
                  <Skeleton line width="60%" />
                </Card>
              ))}
            </Grid>
          </Loading>
        </Column>
      ) : groups.length === 0 ? (
        <Empty
          fill
          icon={<Icon name="search" />}
          title={`No harness matches "${query}"`}
          description="Clear the filter to see all seven coding-agent harnesses and any registered portable copies."
          action={<Button variant="outline" onClick={() => onQueryChange('')}>Show all harnesses</Button>}
        />
      ) : (
        <Column gap="lg" pad="lg">
          {warningItems.length > 0 ? (
            <Note
              tone="warning"
              announce={false}
              title="Discovery warnings"
              items={warningItems}
            />
          ) : null}
          <Grid min="lg" gap="lg">
            {groups.map((group) => (
              <HarnessCard
                key={group.id}
                group={group}
                selectedTarget={selectedTarget}
                onSelect={onSelect}
              />
            ))}
          </Grid>
        </Column>
      )}
    </Panel>
  );
}
