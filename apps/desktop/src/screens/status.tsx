// Status strip inside Imago's AppWindow: CLI connection badge, current message and catalog counts.
import { Badge, Spacer, Text } from '@acaprino/sigrid/primitives';
import { statusSummary, type AppState } from '../state.ts';

export function Status({ state }: { state: AppState }) {
  const summary = statusSummary(state);
  return (
    <>
      <Badge tone={summary.tone}>{summary.badge}</Badge>
      <Text truncate>{summary.message}</Text>
      <Spacer />
      <Text variant="muted">{summary.meta}</Text>
    </>
  );
}
