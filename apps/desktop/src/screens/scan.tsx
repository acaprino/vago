// Scan folder dialog: runs `vago scan <folder> --json` to discover portable copies and Mukade sandboxes.
import { useState } from 'react';
import { Dialog, FormField, Note } from '@acaprino/sigrid/components';
import { Button, Column, Icon, Input, Spacer, Text } from '@acaprino/sigrid/primitives';
import { api, errorText } from '../api.ts';
import type { ScanReport } from '../types.ts';

interface ScanDialogProps {
  readonly open: boolean;
  readonly onOpenChange: (open: boolean) => void;
  readonly onScanned: (report: ScanReport) => void;
}

export function ScanDialog({ open, onOpenChange, onScanned }: ScanDialogProps) {
  const [folder, setFolder] = useState('');
  const [scanning, setScanning] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [report, setReport] = useState<ScanReport | null>(null);

  const handleOpenChange = (next: boolean) => {
    if (!next) {
      setError(null);
      setReport(null);
    }
    onOpenChange(next);
  };

  const runScan = async () => {
    const trimmed = folder.trim();
    if (!trimmed) {
      setError('Enter an existing folder path to scan.');
      return;
    }
    setScanning(true);
    setError(null);
    setReport(null);
    try {
      const result = await api.scanFolder(trimmed);
      setReport(result);
      onScanned(result);
    } catch (err) {
      setError(errorText(err));
    } finally {
      setScanning(false);
    }
  };

  const foundItems = report?.found.map(
    (item) => `${item.name} (${item.harness}, ${item.origin}) — ${item.folder}`,
  );

  return (
    <Dialog
      open={open}
      onOpenChange={handleOpenChange}
      title="Scan folder for portable copies"
      description="Find Vago portable folders (vago-portable.json) and Mukade sandboxes inside a folder and register them."
      width="md"
      footer={(
        <>
          <Button variant="outline" onClick={() => handleOpenChange(false)}>
            Close
          </Button>
          <Spacer />
          <Button
            variant="default"
            onAction={runScan}
            loading={scanning}
            loadingText="Scanning…"
          >
            <Icon name="folder" />Scan folder
          </Button>
        </>
      )}
    >
      <Column gap="md">
        <FormField
          label="Folder path"
          help="Vago scans subdirectories (up to 6 levels deep) without modifying any discovered folder."
          error={error ?? undefined}
          required
        >
          <Input
            placeholder={'D:\\Portables or ~/portables'}
            autoComplete="off"
            spellCheck={false}
            value={folder}
            onChange={(event) => {
              setFolder(event.target.value);
              if (error) setError(null);
            }}
            onKeyDown={(event) => {
              if (event.key === 'Enter') {
                event.preventDefault();
                void runScan();
              }
            }}
          />
        </FormField>
        {report ? (
          <Note
            tone={report.found.length > 0 ? 'success' : 'info'}
            title={
              report.found.length > 0
                ? `Found ${report.found.length} portable cop${report.found.length === 1 ? 'y' : 'ies'} (${report.added} added)`
                : 'No portable copies found'
            }
            items={foundItems}
          >
            <Text as="p">
              {report.found.length > 0
                ? 'Registered entries now appear under their harness cards.'
                : 'No vago-portable.json markers or Mukade sandboxes were found in that folder.'}
            </Text>
          </Note>
        ) : null}
      </Column>
    </Dialog>
  );
}
