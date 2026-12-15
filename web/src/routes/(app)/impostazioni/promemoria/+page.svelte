<script lang="ts">
	import { resolve } from '$app/paths';
	import type { Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { date, dateTime } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { documentDays, policyText, reminderTemplates } from '#lib/reminders.js';
	import { money } from '#lib/revenue.js';
	import StatusChip from '../email-inviate/status-chip.svelte';
	import DocumentDialog from './document-dialog.svelte';
	import PolicyDialog from './policy-dialog.svelte';
	import type { PageProps } from './$types';

	/** Promemoria e solleciti automatici: le regole, chi li riceverà e quelli già partiti. */
	let { data }: PageProps = $props();

	type Entity = (typeof data.entities)[number];
	type DocType = Schemas['DocumentType'];
	type Upcoming = Schemas['UpcomingReminder'];
	type Sent = Schemas['SentEmailRow'];

	let policyDialog: PolicyDialog;
	let documentDialog: DocumentDialog;
	const active = (e: Entity) => !!(e.policy?.reminders?.length || e.policy?.notices?.length);
	const label = (template: string) => reminderTemplates[template]?.() ?? template;
	const logHref = `${resolve('/(app)/impostazioni/email-inviate')}?tipo=${Object.keys(reminderTemplates).join(',')}`;
</script>

{#snippet state(on: boolean)}
	<Badge variant={on ? 'default' : 'outline'}>{on ? m.rem_active() : m.rem_inactive()}</Badge>
{/snippet}

{#snippet entityName(e: Entity)}<span class="font-medium">{e.name}</span>{/snippet}
{#snippet entityDays(e: Entity)}{policyText(e.policy) || '—'}{/snippet}
{#snippet entityState(e: Entity)}{@render state(active(e))}{/snippet}
{#snippet entityMenu(e: Entity)}
	<RowMenu name={e.name} actions={[{ label: m.edit(), onselect: () => policyDialog.edit(e) }]} />
{/snippet}

{#snippet typeName(t: DocType)}<span class="font-medium">{t.name}</span>{/snippet}
{#snippet typeDays(t: DocType)}{documentDays(t.reminder_days) || '—'}{/snippet}
{#snippet typeState(t: DocType)}{@render state(t.reminder_days.length > 0)}{/snippet}
{#snippet typeMenu(t: DocType)}
	<RowMenu name={t.name} actions={[{ label: m.edit(), onselect: () => documentDialog.edit(t) }]} />
{/snippet}

{#snippet onCell(r: Upcoming)}<span class="whitespace-nowrap tabular-nums">{date(r.on)}</span
	>{/snippet}
{#snippet whoCell(r: Upcoming)}
	<a class="font-medium hover:underline" href={resolve('/(app)/persone/[id]', { id: r.person_id })}
		>{r.person_name}</a
	>
{/snippet}
{#snippet whatCell(r: Upcoming)}
	{label(r.template)}
	<span class="block text-xs text-muted-foreground">
		{r.subject} · {date(r.due_date)}{#if r.left_cents != null}
			· {money(r.left_cents)}{/if}
	</span>
{/snippet}
{#snippet toCell(r: Upcoming)}
	{#if r.recipients.length}<span class="break-all">{r.recipients.join(', ')}</span>
	{:else}<Badge variant="outline">{m.rem_no_email()}</Badge>{/if}
{/snippet}

{#snippet sentWhen(r: Sent)}<span class="whitespace-nowrap tabular-nums"
		>{dateTime(r.queued_at)}</span
	>{/snippet}
{#snippet sentWhat(r: Sent)}
	<a
		class="font-medium hover:underline"
		href={resolve('/(app)/impostazioni/email-inviate/[id]', { id: r.id })}>{r.subject || r.kind}</a
	>
{/snippet}
{#snippet sentTo(r: Sent)}<span class="break-all">{r.recipient}</span>{/snippet}
{#snippet sentState(r: Sent)}<StatusChip status={r.status} />{/snippet}

<svelte:head><title>{m.nav_reminders()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.nav_reminders()} description={m.rem_description()} />

<PageSection bare title={m.rem_installments()}>
	{#snippet description()}{m.rem_installments_hint()}{/snippet}
	<DataTable
		rows={data.entities}
		key={(e) => e.id}
		name={(e) => e.name}
		label={m.rem_installments()}
		menu={entityMenu}
		columns={[
			{ label: m.org_name(), cell: entityName, primary: true },
			{ label: m.rem_when(), cell: entityDays },
			{ label: m.se_status(), cell: entityState, end: true }
		] satisfies Column<Entity>[]}
		empty={{ title: m.rem_no_entities() }}
	/>
</PageSection>

<PageSection bare title={m.rem_documents()}>
	{#snippet description()}{m.rem_documents_hint()}{/snippet}
	<DataTable
		rows={data.types}
		key={(t) => t.id}
		name={(t) => t.name}
		label={m.rem_documents()}
		menu={typeMenu}
		columns={[
			{ label: m.org_name(), cell: typeName, primary: true },
			{ label: m.rem_when(), cell: typeDays },
			{ label: m.se_status(), cell: typeState, end: true }
		] satisfies Column<DocType>[]}
		empty={{ title: m.doctypes_empty() }}
	/>
</PageSection>

<PageSection bare title={m.rem_upcoming()} count={data.upcoming.length}>
	{#snippet description()}{m.rem_upcoming_hint({ days: data.ahead })}{/snippet}
	<DataTable
		rows={data.upcoming}
		key={(r) => `${r.on} ${r.template} ${r.person_id} ${r.subject} ${r.due_date}`}
		name={(r) => r.person_name}
		label={m.rem_upcoming()}
		columns={[
			{ label: m.se_when(), cell: onCell, end: true },
			{ label: m.members_name(), cell: whoCell, primary: true },
			{ label: m.rem_what(), cell: whatCell },
			{ label: m.se_recipient(), cell: toCell }
		] satisfies Column<Upcoming>[]}
		empty={{ title: m.rem_upcoming_empty({ days: data.ahead }) }}
	/>
</PageSection>

{#if data.log}
	<PageSection bare title={m.rem_log()} count={data.log.total}>
		{#snippet action()}
			<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- viene da resolve(), più il filtro -->
			<Button variant="outline" size="sm" href={logHref}>{m.rem_log_all()}</Button>
		{/snippet}
		<DataTable
			rows={data.log.items}
			key={(r) => r.id}
			name={(r) => r.subject || r.kind}
			label={m.rem_log()}
			columns={[
				{ label: m.se_when(), cell: sentWhen },
				{ label: m.se_subject(), cell: sentWhat, primary: true },
				{ label: m.se_recipient(), cell: sentTo },
				{ label: m.se_status(), cell: sentState, end: true }
			] satisfies Column<Sent>[]}
			empty={{ title: m.rem_log_empty() }}
		/>
	</PageSection>
{/if}

<PolicyDialog bind:this={policyDialog} />
<DocumentDialog bind:this={documentDialog} />
