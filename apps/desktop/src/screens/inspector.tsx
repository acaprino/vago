// Details inspector docked at the end of AppWindow showing live `vago describe --json` output.
import { DescriptionList, Empty, Note, type DescriptionItem } from '@acaprino/sigrid/components';
import { Inspector } from '@acaprino/sigrid/layout';
import {
  Button,
  Cluster,
  Column,
  Icon,
  Loading,
  Section,
  Skeleton,
  Text,
  TextList,
} from '@acaprino/sigrid/primitives';
import {
  formatSize,
  mergeInspectorRecord,
  shortPartName,
  type LoadStatus,
} from '../state.ts';
import type { HomeInspection, InstallationDescription, InstallationRecord } from '../types.ts';

interface HarnessInspectorProps {
  readonly record: InstallationRecord | null;
  readonly description: InstallationDescription | null;
  readonly describeStatus: LoadStatus;
  readonly describeError: string | null;
  readonly open: boolean;
  readonly onOpenChange: (open: boolean) => void;
  readonly onRefreshDescription: () => Promise<void>;
}

const OPERATION_WAIT_REASON = 'Available once modifying operations land in phases 4 and 5';

function HomeDetailsSection({
  active,
  description,
  inspection,
  describeStatus,
}: {
  active: InstallationRecord;
  description: InstallationDescription | null;
  inspection: HomeInspection | null;
  describeStatus: LoadStatus;
}) {
  const existingParts = inspection?.parts.filter((part) => part.exists) ?? [];
  const homeItems: (DescriptionItem | null)[] = [
    { name: 'Path', value: active.home.path ?? '—', code: Boolean(active.home.path) },
    { name: 'Source', value: active.home.source, code: true },
    { name: 'Size', value: active.home.exists ? formatSize(active.home.size_bytes, active.home.size_approximate) : 'Not created yet' },
    {
      name: 'Login',
      value: active.home.login_note
        ? `${active.home.login_present ? 'Present' : 'Not detected'} (${active.home.login_note})`
        : active.home.login_present
          ? 'Present'
          : 'Not detected',
    },
    active.config?.path
      ? { name: 'Config', value: `${active.config.path} (${active.config.source})`, code: true }
      : null,
    description?.sharing_home_with && description.sharing_home_with.length > 0
      ? { name: 'Shared with', value: description.sharing_home_with.join(', ') }
      : null,
    inspection?.hermes_profiles && inspection.hermes_profiles.length > 0
      ? {
          name: 'Profiles',
          value: inspection.hermes_active_profile
            ? `${inspection.hermes_profiles.join(', ')} (active: ${inspection.hermes_active_profile})`
            : inspection.hermes_profiles.join(', '),
        }
      : null,
  ];

  return (
    <Section title="Home" level={3} icon={<Icon name="folder" />}>
      <DescriptionList aria-label={`${active.name} home`} items={homeItems} />
      {describeStatus === 'loading' && !inspection ? (
        <Loading label="Inspecting home entries">
          <Column gap="xs">
            <Skeleton line />
            <Skeleton line width="80%" />
            <Skeleton line width="65%" />
          </Column>
        </Loading>
      ) : existingParts.length > 0 ? (
        <DescriptionList
          aria-label={`${active.name} home entries`}
          values="end"
          items={existingParts.map((part) => ({
            name: shortPartName(part.path, active.home.path),
            value: formatSize(part.size_bytes, part.size_approximate),
            note: part.disposable && part.verified ? 'disposable' : part.kind,
          }))}
        />
      ) : null}
    </Section>
  );
}

function CoTenantsSection({ inspection }: { inspection: HomeInspection }) {
  if (inspection.co_tenants.length === 0 && inspection.services.length === 0) {
    return null;
  }
  return (
    <Section title="Co-tenants and services" level={3} icon={<Icon name="layers" />}>
      <DescriptionList
        aria-label="Co-tenants and background services"
        items={[
          ...inspection.co_tenants.map((tenant) => ({
            name: tenant.name,
            value: `${tenant.present ? 'Present' : 'Not detected'} — ${tenant.impact}`,
          })),
          ...inspection.services.map((svc) => ({
            name: svc.name,
            value: svc.running
              ? `Running${svc.pid ? ` (PID ${svc.pid})` : ''}${svc.stop_command ? ` · stop: ${svc.stop_command}` : ''}`
              : `Stopped${svc.stop_command ? ` · stop: ${svc.stop_command}` : ''}`,
          })),
        ]}
      />
    </Section>
  );
}

export function HarnessInspector({
  record,
  description,
  describeStatus,
  describeError,
  open,
  onOpenChange,
  onRefreshDescription,
}: HarnessInspectorProps) {
  const active = mergeInspectorRecord(record, description);
  const inspection = description?.inspection ?? null;
  const conflictLines: string[] = [];
  if (active) {
    for (const conflict of active.home.conflicts) {
      conflictLines.push(`${conflict.source}: ${conflict.path}`);
    }
    for (const unreadable of active.home.unreadable_sources ?? []) {
      conflictLines.push(`unreadable — ${unreadable}`);
    }
  }

  const summaryItems: (DescriptionItem | null)[] = active
    ? [
        { name: 'Target', value: active.target, code: true },
        {
          name: 'Status',
          value: active.bundled
            ? `${active.status} (bundled, not managed)`
            : active.active
              ? `${active.status} (active on PATH)`
              : active.status,
        },
        { name: 'Kind', value: active.origin === 'mukade_sandbox' ? 'portable (Mukade sandbox)' : active.kind },
        { name: 'Method', value: active.method, code: true },
        { name: 'Version', value: active.version ?? '—', code: Boolean(active.version) },
        active.latest_version ? { name: 'Latest', value: active.latest_version, code: true } : null,
        {
          name: 'Executable',
          value: active.executable?.path ?? 'Not found',
          code: Boolean(active.executable),
        },
        active.folder ? { name: 'Folder', value: active.folder, code: true } : null,
        description?.versions_kept && description.versions_kept.length > 0
          ? { name: 'Versions kept', value: description.versions_kept.join(', '), code: true }
          : null,
      ]
    : [];

  return (
    <Inspector
      title={active ? active.name : 'Details'}
      open={open}
      onOpenChange={onOpenChange}
      storageKey="vago.inspector"
      footer={(
        <Cluster gap="sm" justify="between">
          <Button variant="outline" size="sm" onClick={() => onOpenChange(false)}>
            Close details
          </Button>
          {active ? (
            <Button
              variant="ghost"
              size="sm"
              onAction={onRefreshDescription}
              loading={describeStatus === 'loading'}
              loadingText="Refreshing…"
            >
              <Icon name="refresh" />Reload
            </Button>
          ) : null}
        </Cluster>
      )}
    >
      {active ? (
        <Column gap="lg" pad="md">
          {describeStatus === 'error' ? (
            <Note
              tone="error"
              title="Could not load installation details"
              actions={(
                <Button variant="outline" size="sm" onAction={onRefreshDescription}>
                  <Icon name="refresh" />Retry
                </Button>
              )}
            >
              {describeError}
            </Note>
          ) : null}

          {active.marker_error ? (
            <Note tone="error" announce={false} title="Unreadable or incompatible portable marker">
              {active.marker_error}
            </Note>
          ) : null}

          {description?.moved_recovery ? (
            <Note tone="warning" announce={false} title="Portable folder moved">
              {description.moved_recovery}
            </Note>
          ) : null}

          {active.interrupted_operation ? (
            <Note tone="warning" announce={false} title="Interrupted operation lock">
              {active.interrupted_operation}
            </Note>
          ) : null}

          {conflictLines.length > 0 ? (
            <Note
              tone="warning"
              announce={false}
              title="Home resolution warning"
              items={conflictLines}
            >
              Other sources point to a different home folder or could not be read.
            </Note>
          ) : null}

          {inspection && inspection.credential_overrides.length > 0 ? (
            <Note tone="info" announce={false} title="Credential overrides active">
              <Text as="p">
                Environment variables set (values not read): {inspection.credential_overrides.join(', ')}
              </Text>
            </Note>
          ) : null}

          <DescriptionList aria-label={`${active.name} summary`} items={summaryItems} />

          <HomeDetailsSection
            active={active}
            description={description}
            inspection={inspection}
            describeStatus={describeStatus}
          />

          {inspection ? <CoTenantsSection inspection={inspection} /> : null}

          {inspection && inspection.outside_writes.length > 0 ? (
            <Section title="Stays outside home" level={3} icon={<Icon name="info" />}>
              <TextList items={inspection.outside_writes} />
            </Section>
          ) : null}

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
                <Icon name="clock" />Reset
              </Button>
            </Cluster>
          </Section>
        </Column>
      ) : (
        <Empty
          fill
          icon={<Icon name="package" />}
          title="No installation selected"
          description="Select any harness copy to inspect its home folder, login state, co-tenants and services."
        />
      )}
    </Inspector>
  );
}
