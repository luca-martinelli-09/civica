<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import ActivityIcon from '@lucide/svelte/icons/activity';
	import CalendarIcon from '@lucide/svelte/icons/calendar';
	import UserIcon from '@lucide/svelte/icons/user';
	import type { Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import Pagination from '#lib/components/app/pagination.svelte';
	import { clearFilters, filtering, type FilterField } from '#lib/filters.js';
	import { dateTime } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { actionLabel } from '../actions.js';
	import type { PageProps } from './$types';

	/** Il registro delle azioni degli operatori: chi, cosa, su quale oggetto, quando, da dove. */
	let { data }: PageProps = $props();
	type Row = Schemas['OperatorAction'];

	const fields = $derived<FilterField[]>([
		{
			key: 'operatore',
			label: m.console_operator(),
			icon: UserIcon,
			kind: 'select',
			options: data.log.operators.map((o) => ({ value: o.id, label: o.name }))
		},
		{
			key: 'azione',
			label: m.console_action(),
			icon: ActivityIcon,
			kind: 'select',
			options: data.log.actions.map((a) => ({ value: a, label: actionLabel(a) }))
		},
		{
			key: 'periodo',
			label: m.console_period(),
			icon: CalendarIcon,
			kind: 'date-range',
			params: ['dal', 'al']
		}
	]);
	// dalla scheda di un ente si arriva con `?oggetto=tenant&id=…`: anche questi sono filtri
	const extra = ['oggetto', 'id'];
</script>

<svelte:head><title>{m.console_nav_log()} · {m.console_title()}</title></svelte:head>

{#snippet whenCell(a: Row)}<span class="tabular-nums">{dateTime(a.at)}</span>{/snippet}
{#snippet actionCell(a: Row)}
	<span class="block font-medium">{actionLabel(a.action)}</span>
	<span class="block text-xs text-muted-foreground">{a.operator_name}</span>
{/snippet}
{#snippet targetCell(a: Row)}
	{#if a.target_type === 'tenant' && a.target_id && a.target_name}
		<a
			class="underline-offset-4 hover:underline"
			href={resolve('/console/(area)/enti/[id]', { id: a.target_id })}>{a.target_name}</a
		>
	{:else}
		{a.target_name ?? '—'}
	{/if}
{/snippet}
{#snippet ipCell(a: Row)}<span class="font-mono text-xs">{a.ip ?? '—'}</span>{/snippet}

<PageHeader
	title={m.console_nav_log()}
	count={data.log.total}
	description={m.console_log_description()}
/>

<FilterBar {fields} search={false} />
<DataTable
	rows={data.log.items}
	key={(a) => a.id}
	label={m.console_nav_log()}
	columns={[
		{ label: m.console_action(), cell: actionCell, primary: true },
		{ label: m.console_target(), cell: targetCell },
		{ label: m.console_when(), cell: whenCell, end: true },
		{ label: m.failures_ip(), cell: ipCell, from: 'lg' }
	] satisfies Column<Row>[]}
	empty={{ title: m.console_actions_empty() }}
	filtered={filtering(page.url.searchParams, fields, extra)}
	onclear={() => clearFilters(fields, extra)}
/>
<Pagination total={data.log.total} perPage={data.log.per_page} />
