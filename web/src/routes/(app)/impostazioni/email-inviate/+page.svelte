<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import Pagination from '#lib/components/app/pagination.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { filtering, clearFilters, type FilterField } from '#lib/filters.js';
	import { reload } from '#lib/reload.js';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import CalendarIcon from '@lucide/svelte/icons/calendar';
	import CircleDotIcon from '@lucide/svelte/icons/circle-dot';
	import MailIcon from '@lucide/svelte/icons/mail';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import { dateTime } from '#lib/format.js';
	import { toast } from '#lib/toast.svelte.js';
	import { m } from '#lib/paraglide/messages.js';
	import StatusChip from './status-chip.svelte';
	import { statuses } from './status.js';
	import type { PageProps } from './$types';

	/** Le email dell'ente: filtri, stato e le azioni su ognuna (Ritenta, Annulla, Apri). */
	let { data }: PageProps = $props();

	type Row = Schemas['SentEmailRow'];
	const params = $derived(page.url.searchParams);
	const filterFields = $derived<FilterField[]>([
		{
			key: 'stato',
			label: m.se_status(),
			icon: CircleDotIcon,
			kind: 'select',
			options: Object.entries(statuses).map(([value, s]) => ({ value, label: s.label() }))
		},
		{
			key: 'tipo',
			label: m.se_kind(),
			icon: MailIcon,
			kind: 'select',
			options: data.emails.kinds.map((k) => ({ value: k.code, label: k.name }))
		},
		{
			key: 'periodo',
			label: m.se_period(),
			icon: CalendarIcon,
			kind: 'date-range',
			params: ['dal', 'al']
		}
	]);

	let error = $state<string | null>(null);
	let confirmation = $state<Confirmation | null>(null);
	const href = (r: Row) => resolve('/(app)/impostazioni/email-inviate/[id]', { id: r.id });

	async function retry(r: Row) {
		error = null;
		try {
			await api(`/sent-emails/${r.id}/retry`, { method: 'POST' });
			toast(m.se_retry_done());
			await reload();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
</script>

<svelte:head><title>{m.nav_sent_emails()} · {m.app_name()}</title></svelte:head>

{#snippet whenCell(r: Row)}<span class="whitespace-nowrap tabular-nums"
		>{dateTime(r.queued_at)}</span
	>{/snippet}
{#snippet subjectCell(r: Row)}
	<!-- il link apre la riga anche da tastiera; il clic sulla riga è una scorciatoia -->
	<a class="block max-w-md font-medium underline-offset-4 hover:underline" href={href(r)}
		>{r.subject || r.kind}</a
	>
	<span class="block text-xs text-muted-foreground">{r.kind}</span>
{/snippet}
{#snippet recipientCell(r: Row)}
	<span class="block break-all">{r.recipient}</span>
	{#if r.person_name}<span class="block text-xs text-muted-foreground">{r.person_name}</span>{/if}
{/snippet}
{#snippet statusCell(r: Row)}<StatusChip status={r.status} />{/snippet}
{#snippet rowMenu(r: Row)}
	<RowMenu
		name={r.subject || r.kind}
		actions={[
			{ label: m.se_open(), href: href(r) },
			...(r.status === 'failed' ? [{ label: m.se_retry(), onselect: () => retry(r) }] : []),
			...(r.status === 'queued'
				? [
						{
							label: m.se_cancel(),
							onselect: () =>
								(confirmation = {
									title: m.se_cancel_title(),
									detail: `${r.subject || r.kind} · ${r.recipient}`,
									run: async () => {
										await api(`/sent-emails/${r.id}/cancel`, { method: 'POST' });
										await reload();
									}
								})
						}
					]
				: [])
		]}
	/>
{/snippet}

<PageHeader
	title={m.nav_sent_emails()}
	count={data.emails.total}
	description={m.se_description()}
/>

<FilterBar fields={filterFields} searchLabel={m.se_search()}></FilterBar>
{#if error}<ErrorAlert message={error} />{/if}
<DataTable
	rows={data.emails.items}
	key={(r) => r.id}
	label={m.nav_sent_emails()}
	name={(r) => r.subject || r.kind}
	{href}
	menu={rowMenu}
	muted={(r) => r.status === 'cancelled' || r.status === 'skipped'}
	columns={[
		{ label: m.se_when(), cell: whenCell },
		{ label: m.se_subject(), cell: subjectCell, primary: true },
		{ label: m.se_recipient(), cell: recipientCell, from: 'lg' },
		{ label: m.se_status(), cell: statusCell, end: true }
	] satisfies Column<Row>[]}
	empty={{ title: m.se_empty(), description: m.se_empty_hint() }}
	filtered={filtering(params, filterFields, ['cerca'])}
	onclear={() => clearFilters(filterFields, ['cerca'])}
/>
<Pagination total={data.emails.total} perPage={data.emails.per_page} />

<ConfirmDialog bind:confirmation />
