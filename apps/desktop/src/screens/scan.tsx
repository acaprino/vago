// Scan folder dialog: runs `vago scan <folder> --json` to discover portable copies and Mukade sandboxes.
import { useEffect, useRef, useState } from 'react';
import { ChangeSummary, Dialog, Disclosure, FormField, Note } from '@acaprino/sigrid/components';
import { Button, Column, Icon, Input, Spacer, Text, TextList } from '@acaprino/sigrid/primitives';
import { api, errorText } from '../api.ts';
import { stripOuterQuotes } from '../state.ts';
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
  const seqRef = useRef(0);
  const openRef = useRef(open);

  useEffect(() => {
    openRef.current = open;
    if (!open) {
      seqRef.current += 1;
      setScanning(false);
      setError(null);
      setReport(null);
    }
  }, [open]);

  const handleOpenChange = (next: boolean) => {
    if (!next) {
      seqRef.current += 1;
      setScanning(false);
      setError(null);
      setReport(null);
    }
    onOpenChange(next);
  };

  const runScan = async () => {
    const cleaned = stripOuterQuotes(folder);
    if (!cleaned) {
      setError('Enter an existing folder path to scan.');
      return;
    }
    const seq = ++seqRef.current;
    setScanning(true);
    setError(null);
    setReport(null);
    try {
      const result = await api.scanFolder(cleaned);
      if (!openRef.current || seq !== seqRef.current) return;
      setReport(result);
      onScanned(result);
    } catch (err) {
      if (!openRef.current || seq !== seqRef.current) return;
      setError(errorText(err));
    } finally {
      if (openRef.current && seq === seqRef.current) {
        setScanning(false);
      }
    }
  };

  const foundItems = report?.found.map(
    (item) => `${item.name} (${item.harness}, ${item.origin}) — ${item.folder}`,
  );
  const warningItems = report?.warnings ?? [];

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
          help="Vago scans subdirectories (up to 6 levels deep) without modifying any discovered folder. Surrounding quotes from Windows Copy as path are stripped automatically."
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
        <Text role="status" srOnly>
          {report ? `Portable copies found ${report.found.length}. New registrations ${report.added}. Scan warnings ${warningItems.length}.` : ''}
        </Text>
        {report ? (
          <Column gap="sm">
            <ChangeSummary title="Scan results" icon="folder" changes={[
              { label: 'Portable copies found', change: String(report.found.length) },
              { label: 'Registered copies', change: report.added > 0 ? `+${report.added}` : '0', tone: report.added > 0 ? 'good' : 'neutral' },
              { label: 'Scan warnings', change: String(warningItems.length), tone: warningItems.length ? 'warning' : 'neutral' },
            ]} />
            {foundItems?.length ? (
              <Disclosure label="Discovered copies"><TextList items={foundItems} /></Disclosure>
            ) : null}
          </Column>
        ) : null}
        {warningItems.length > 0 ? (
          <Note
            tone="warning"
            title="Skipped unreadable or incompatible markers"
            items={warningItems}
          />
        ) : null}
      </Column>
    </Dialog>
  );
}
