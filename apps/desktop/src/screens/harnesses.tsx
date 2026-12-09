// Harnesses view: one Sigrid Card per catalog harness, searchable with Ctrl+F, opening details in the Inspector.
import type { RefObject } from 'react';
import { DescriptionList, Empty, Note } from '@acaprino/sigrid/components';
import { Panel } from '@acaprino/sigrid/layout';
import { Badge, Button, Card, Cluster, Column, Grid, Icon, Input, Text } from '@acaprino/sigrid/primitives';
import { HARNESS_CATALOG } from '../catalog.ts';
import { filterHarnesses } from '../state.ts';
import type { HarnessCatalogEntry, HarnessId, StartupInfo } from '../types.ts';

interface HarnessesScreenProps {
  readonly searchRef: RefObject<HTMLInputElement | null>;
  readonly query: string;
  readonly onQueryChange: (next: string) => void;
  readonly selected: HarnessId | null;
  readonly onSelect: (id: HarnessId) => void;
  readonly startup: StartupInfo | null;
}

function HarnessCard({
  entry,
  selected,
  onSelect,
}: {
  entry: HarnessCatalogEntry;
  selected: boolean;
  onSelect: (id: HarnessId) => void;
}) {
  return (
    <Card
      as="section"
      title={entry.display}
      description={entry.homeSummary}
      end={selected ? <Badge tone="info">Selected</Badge> : <Badge variant="secondary">Catalog</Badge>}
      onClick={() => onSelect(entry.id)}
    >
      <DescriptionList
        aria-label={`${entry.display} summary`}
        items={[
          { name: 'Id', value: entry.id, code: true },
          { name: 'Command', value: entry.command, code: true },
          { name: 'Methods', value: entry.methods.join(', ') },
          { name: 'Portable', value: entry.portablePlan },
        ]}
      />
    </Card>
  );
}

export function HarnessesScreen({
  searchRef,
  query,
  onQueryChange,
  selected,
  onSelect,
  startup,
}: HarnessesScreenProps) {
  const visible = filterHarnesses(HARNESS_CATALOG, query);
  const subtitle = startup
    ? `${visible.length} of ${HARNESS_CATALOG.length} harnesses · CLI ${startup.identity.version}`
    : `${visible.length} of ${HARNESS_CATALOG.length} harnesses`;

  return (
    <Panel
      title="Harnesses"
      subtitle={subtitle}
      tools={(
        <Cluster gap="sm">
          <Input
            ref={searchRef}
            short="md"
            aria-label="Filter harnesses"
            placeholder="Filter by name, id or command"
            autoComplete="off"
            spellCheck={false}
            value={query}
            onChange={(event) => onQueryChange(event.target.value)}
          />
          {query ? (
            <Button variant="ghost" size="sm" onClick={() => onQueryChange('')}>
              Clear filter
            </Button>
          ) : null}
        </Cluster>
      )}
    >
      {visible.length === 0 ? (
        <Empty
          fill
          icon={<Icon name="search" />}
          title={`No harness matches "${query}"`}
          description="Clear the filter to see all seven coding-agent harnesses managed by Vago."
          action={<Button variant="outline" onClick={() => onQueryChange('')}>Show all harnesses</Button>}
        />
      ) : (
        <Column gap="lg" pad="lg">
          <Note
            tone="info"
            announce={false}
            title="Desktop shell connected to the vago CLI"
          >
            <Text as="p">
              Select any harness card to inspect its catalog entry and planned operations. Live installation discovery (vago list) and system or portable actions plug in as phases 2 to 5 land.
            </Text>
          </Note>
          <Grid min="lg" gap="lg">
            {visible.map((entry) => (
              <HarnessCard
                key={entry.id}
                entry={entry}
                selected={selected === entry.id}
                onSelect={onSelect}
              />
            ))}
          </Grid>
        </Column>
      )}
    </Panel>
  );
}
