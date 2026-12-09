// Settings dialog opened from the command palette or actions bar: appearance, glass, zoom, motion, sound and CLI identity.
import { useGlass, useMotionChoice, useNotify, useSoundChoice, useWindow } from '@acaprino/imago';
import { MotionChoice, SoundSettings, useCommandPalette } from '@acaprino/sigrid/assemblies';
import { DescriptionList, Dialog, SettingRow } from '@acaprino/sigrid/components';
import { Button, Column, Icon, Section, Select, Spacer, Switch } from '@acaprino/sigrid/primitives';
import { errorText } from '../api.ts';
import { ZOOM_OPTIONS, nearestZoomValue } from '../state.ts';
import type { StartupInfo } from '../types.ts';

interface SettingsDialogProps {
  readonly open: boolean;
  readonly onOpenChange: (open: boolean) => void;
  readonly startup: StartupInfo | null;
}

export function SettingsDialog({ open, onOpenChange, startup }: SettingsDialogProps) {
  const [glass, setGlass] = useGlass();
  const [motion, changeMotion] = useMotionChoice();
  const [sound, changeSound] = useSoundChoice();
  const window_ = useWindow();
  const notify = useNotify();
  const palette = useCommandPalette();

  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      title="Settings"
      description="Appearance, motion, sound and CLI identity"
      width="lg"
      footer={(
        <>
          <Spacer />
          <Button variant="default" onClick={() => onOpenChange(false)}>Close</Button>
        </>
      )}
    >
      <Column gap="lg">
        <Section title="Appearance" level={3} icon={<Icon name="appearance" />}>
          <SettingRow
            label="Theme"
            description="Toggle light or dark from the title bar, or choose Light, Dark or System in Commands."
            control={(
              <Button
                variant="outline"
                size="sm"
                onClick={() => {
                  onOpenChange(false);
                  palette.setOpen(true);
                }}
              >
                Open commands
              </Button>
            )}
          />
          {window_.own ? (
            <SettingRow
              label="Glass window"
              description="Windows acrylic behind the page. Applies immediately and persists between starts."
              control={<Switch aria-label="Glass window" checked={glass} onCheckedChange={setGlass} />}
            />
          ) : null}
          {window_.own ? (
            <SettingRow
              label="Window zoom"
              description="Scales the whole interface. Also available with Ctrl+=, Ctrl+- and Ctrl+0."
              control={(
                <Select
                  aria-label="Window zoom"
                  size="sm"
                  options={ZOOM_OPTIONS}
                  value={nearestZoomValue(window_.zoom)}
                  onValueChange={(value) => {
                    void window_.setZoom(Number(value)).catch((err: unknown) => {
                      notify(errorText(err), { id: 'vago.zoom', kind: 'error' });
                    });
                  }}
                />
              )}
            />
          ) : null}
        </Section>
        <Section title="Motion" level={3} icon={<Icon name="play" />}>
          <MotionChoice value={motion} onChange={changeMotion} />
        </Section>
        <Section title="Sound" level={3} icon={<Icon name="notifications" />}>
          <SoundSettings value={sound} onChange={changeSound} />
        </Section>
        <Section title="Command line" level={3} icon={<Icon name="terminal" />}>
          <DescriptionList
            aria-label="Vago command line identity"
            items={[
              { name: 'Program', value: startup?.identity.name ?? 'vago', code: true },
              { name: 'Version', value: startup?.identity.version ?? '—', code: true },
              { name: 'Target', value: startup?.identity.target ?? '—', code: true },
              { name: 'Executable', value: startup?.cli_path ?? 'not connected', code: true },
            ]}
          />
        </Section>
      </Column>
    </Dialog>
  );
}
