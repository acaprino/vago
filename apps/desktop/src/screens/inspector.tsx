// Details inspector docked at the end of AppWindow for the selected harness.
import { DescriptionList, Empty, Note } from '@acaprino/sigrid/components';
import { Inspector } from '@acaprino/sigrid/layout';
import { Button, Cluster, Column, Icon, Section } from '@acaprino/sigrid/primitives';
import type { HarnessCatalogEntry } from '../types.ts';

interface HarnessInspectorProps {
  readonly harness: HarnessCatalogEntry | null;
  readonly open: boolean;
  readonly onOpenChange: (open: boolean) => void;
}

const OPERATION_WAIT_REASON = 'Available once the harness finder and operations land in the vago CLI';

export function HarnessInspector({ harness, open, onOpenChange }: HarnessInspectorProps) {
  return (
    <Inspector
      title={harness ? harness.display : 'Details'}
      open={open}
      onOpenChange={onOpenChange}
      storageKey="vago.inspector"
      footer={(
        <Button variant="outline" size="sm" onClick={() => onOpenChange(false)}>
          Close details
        </Button>
      )}
    >
      {harness ? (
        <Column gap="lg" pad="md">
          <DescriptionList
            aria-label={`${harness.display} details`}
            items={[
              { name: 'Harness id', value: harness.id, code: true },
              { name: 'Executable', value: harness.command, code: true },
              { name: 'Home', value: harness.homeSummary, code: true },
              { name: 'Install methods', value: harness.methods.join(', ') },
              { name: 'Portable copy', value: harness.portablePlan },
            ]}
          />
          <Section title="Planned actions" level={3} icon={<Icon name="wrench" />}>
            <Cluster gap="sm">
              <Button variant="outline" size="sm" disabled disabledReason={OPERATION_WAIT_REASON}>
                <Icon name="download" />Install
              </Button>
              <Button variant="outline" size="sm" disabled disabledReason={OPERATION_WAIT_REASON}>
                <Icon name="refresh" />Update
              </Button>
              <Button variant="outline" size="sm" disabled disabledReason={OPERATION_WAIT_REASON}>
                <Icon name="wrench" />Repair
              </Button>
              <Button variant="outline" size="sm" disabled disabledReason={OPERATION_WAIT_REASON}>
                <Icon name="delete" />Clean
              </Button>
              <Button variant="outline" size="sm" disabled disabledReason={OPERATION_WAIT_REASON}>
                <Icon name="play" />Run
              </Button>
            </Cluster>
          </Section>
          <Note
            tone="info"
            announce={false}
            title="Plan before every change"
          >
            Every modifying action in Vago previews its exact plan, affected home and sizes from the CLI before running.
          </Note>
        </Column>
      ) : (
        <Empty
          fill
          icon={<Icon name="package" />}
          title="No harness selected"
          description="Select a harness card to inspect its home, install methods and planned operations."
        />
      )}
    </Inspector>
  );
}
