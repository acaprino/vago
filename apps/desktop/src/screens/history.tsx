// History view: lists operations recorded in Vago's journal (journal.jsonl).
import { Empty, ItemList, ItemRow } from '@acaprino/sigrid/components';
import { Panel } from '@acaprino/sigrid/layout';
import { Badge, Button, Column, Icon } from '@acaprino/sigrid/primitives';
import type { JournalEntry } from '../types.ts';

interface HistoryScreenProps {
  readonly entries: readonly JournalEntry[];
  readonly onGoToHarnesses: () => void;
}

const OUTCOME_TONE: Record<JournalEntry['outcome'], 'success' | 'warning' | 'danger'> = {
  ok: 'success',
  refused: 'warning',
  interrupted: 'warning',
  failed: 'danger',
};

export function HistoryScreen({ entries, onGoToHarnesses }: HistoryScreenProps) {
  return (
    <Panel
      title="History"
      subtitle={`${entries.length} recorded operation${entries.length === 1 ? '' : 's'}`}
    >
      {entries.length === 0 ? (
        <Empty
          fill
          icon={<Icon name="history" />}
          title="No operations recorded yet"
          description="Every install, update, repair, clean, reset or uninstall writes its plan and outcome to journal.jsonl before acting."
          action={(
            <Button variant="outline" onClick={onGoToHarnesses}>
              <Icon name="package" />Back to Harnesses
            </Button>
          )}
        />
      ) : (
        <Column gap="md" pad="lg">
          <ItemList aria-label="Operation history">
            {entries.map((entry) => (
              <ItemRow
                key={entry.id}
                plain
                title={`${entry.operation} · ${entry.target}`}
                description={entry.detail}
                meta={entry.timestamp}
                end={<Badge tone={OUTCOME_TONE[entry.outcome]}>{entry.outcome}</Badge>}
              />
            ))}
          </ItemList>
        </Column>
      )}
    </Panel>
  );
}
