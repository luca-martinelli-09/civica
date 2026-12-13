<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import DescList from '#lib/components/app/desc-list.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import DocumentPreview from '#lib/components/templates/document-preview.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { reload } from '#lib/reload.js';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import { dateTime } from '#lib/format.js';
	import { toast } from '#lib/toast.svelte.js';
	import { m } from '#lib/paraglide/messages.js';
	import StatusChip from '../status-chip.svelte';
	import ResendDialog from '../resend-dialog.svelte';
	import { skipReasons, statuses } from '../status.js';
	import type { PageProps } from './$types';

	/** Un'email del registro: tentativi, errore, origine, rinvii e l'anteprima senza segreti. */
	let { data }: PageProps = $props();

	const e = $derived(data.email);
	const list = resolve('/(app)/impostazioni/email-inviate');
	const open = (id: string) => resolve('/(app)/impostazioni/email-inviate/[id]', { id });
	const canResend = $derived(
		e.resend !== 'none' && ['sent', 'failed', 'bounced'].includes(e.status)
	);

	let error = $state<string | null>(null);
	let confirmation = $state<Confirmation | null>(null);
	let resending = $state<Schemas['SentEmail'] | null>(null);

	const sources: Record<string, { label: () => string; href?: (id: string) => string }> = {
		booking: {
			label: m.se_source_booking,
			href: (id) => resolve('/(app)/prenotazioni/[id]', { id })
		},
		enrollment: {
			label: m.se_source_enrollment,
			href: (id) => resolve('/(app)/iscrizioni/[id]', { id })
		},
		fiscal_document: { label: m.se_source_fiscal_document },
		estimate: { label: m.se_source_estimate }
	};
	const source = $derived(e.source_type ? sources[e.source_type] : undefined);

	async function retry() {
		error = null;
		try {
			await api(`/sent-emails/${e.id}/retry`, { method: 'POST' });
			toast(m.se_retry_done());
			await reload();
		} catch (err) {
			error = err instanceof ApiError ? err.message : m.error_internal();
		}
	}

	type Row = Schemas['SentEmailRow'];
	const resendColumns: Column<Row>[] = [
		{ label: m.se_when(), cell: whenCell },
		{ label: m.se_recipient(), cell: recipientCell, primary: true },
		{ label: m.se_status(), cell: statusCell, end: true }
	];
</script>

{#snippet whenCell(r: Row)}<span class="tabular-nums">{dateTime(r.queued_at)}</span>{/snippet}
{#snippet recipientCell(r: Row)}
	<!-- il link apre la riga anche da tastiera; il clic sulla riga è una scorciatoia -->
	<a class="break-all underline-offset-4 hover:underline" href={open(r.id)}>{r.recipient}</a>
{/snippet}
{#snippet statusCell(r: Row)}<StatusChip status={r.status} />{/snippet}

<svelte:head><title>{e.subject || e.kind} · {m.app_name()}</title></svelte:head>

<PageHeader
	title={e.subject || e.kind}
	description={`${e.kind} · ${e.recipient}`}
	crumbs={[{ label: m.nav_sent_emails(), href: list }]}
>
	{#if e.status === 'queued'}
		<Button
			variant="outline"
			onclick={() =>
				(confirmation = {
					title: m.se_cancel_title(),
					detail: e.recipient,
					run: async () => {
						await api(`/sent-emails/${e.id}/cancel`, { method: 'POST' });
						await reload();
					}
				})}>{m.se_cancel()}</Button
		>
	{/if}
	{#if e.status === 'failed'}
		<Button onclick={retry}>{m.se_retry()}</Button>
	{/if}
	{#if canResend}
		<Button variant={e.status === 'failed' ? 'outline' : 'default'} onclick={() => (resending = e)}
			>{m.se_resend()}</Button
		>
	{/if}
</PageHeader>

{#if error}<ErrorAlert message={error} />{/if}

<div class="grid gap-4 md:grid-cols-2">
	<PageSection title={m.se_details()}>
		{#snippet action()}<StatusChip status={e.status} />{/snippet}
		<DescList
			items={[
				{ label: m.se_recipient(), value: e.recipient },
				{
					label: m.se_person(),
					value: e.person_name,
					href: e.person_id ? resolve('/(app)/persone/[id]', { id: e.person_id }) : undefined
				},
				{ label: m.se_kind(), value: e.kind },
				{ label: m.se_status(), value: statuses[e.status]?.label() ?? e.status },
				{ label: m.se_queued_at(), value: dateTime(e.queued_at) },
				{ label: m.se_sent_at(), value: e.sent_at ? dateTime(e.sent_at) : null },
				{ label: m.se_attempts(), value: e.attempts },
				{
					label: m.se_last_attempt(),
					value: e.last_attempt_at ? dateTime(e.last_attempt_at) : null
				},
				...(e.error ? [{ label: m.se_error(), value: e.error }] : []),
				...(e.skip_reason
					? [
							{
								label: m.se_skip_reason(),
								value: skipReasons[e.skip_reason]?.() ?? e.skip_reason
							}
						]
					: []),
				...(e.cancelled_at
					? [{ label: m.se_cancelled_at(), value: dateTime(e.cancelled_at) }]
					: []),
				...(source
					? [
							{
								label: m.se_source(),
								value: source.label(),
								href: e.source_id && source.href ? source.href(e.source_id) : undefined
							}
						]
					: []),
				...(e.resent_from_id
					? [{ label: m.se_resent_from(), value: m.se_open(), href: open(e.resent_from_id) }]
					: []),
				...(e.sent_by ? [{ label: m.se_sent_by(), value: e.sent_by }] : [])
			]}
		/>
		{#if e.resend === 'none' && ['sent', 'failed', 'bounced'].includes(e.status)}
			<p class="text-sm text-muted-foreground">{m.se_not_resendable()}</p>
		{/if}
	</PageSection>

	<PageSection title={m.se_preview()}>
		{#if e.preview}
			<p class="text-sm text-muted-foreground">{m.se_preview_note()}</p>
			<DocumentPreview html={e.preview} paper="email" title={m.se_preview()} />
		{:else}
			<p class="text-sm text-muted-foreground">
				{e.resend === 'none' ? m.se_preview_hidden() : m.se_preview_missing()}
			</p>
		{/if}
	</PageSection>
</div>

{#if e.resends.length}
	<PageSection bare title={m.se_resends()}>
		<DataTable
			rows={e.resends}
			key={(r) => r.id}
			label={m.se_resends()}
			href={(r) => open(r.id)}
			columns={resendColumns}
		/>
	</PageSection>
{/if}

<ConfirmDialog bind:confirmation />
<ResendDialog bind:email={resending} ondone={reload} />
