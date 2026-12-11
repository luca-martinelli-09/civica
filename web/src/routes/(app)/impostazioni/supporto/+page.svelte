<script lang="ts">
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { dateTime as when } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Gli accessi del servizio di assistenza all'ente: chi, come chi, perché, quando e che cosa ha cambiato. */
	let { data }: PageProps = $props();

	type A = PageProps['data']['accesses'][number];
	const columns: Column<A>[] = [
		{ label: m.support_when(), cell: whenCell, primary: true },
		{ label: m.support_operator(), cell: operatorCell },
		{ label: m.support_reason(), cell: reasonCell },
		{ label: m.support_changes(), cell: changesCell, right: true }
	];
</script>

{#snippet whenCell(a: A)}
	<span class="tabular-nums">{when(a.started_at)}</span>
	<span class="block text-xs text-muted-foreground">
		{a.claimed_at ? m.support_until({ when: when(a.ends_at) }) : m.support_not_used()}
	</span>
{/snippet}
{#snippet operatorCell(a: A)}
	{a.operator_name}
	<span class="block text-xs text-muted-foreground">{m.support_as({ email: a.account_email })}</span
	>
{/snippet}
{#snippet reasonCell(a: A)}<span class="whitespace-normal">{a.reason}</span>{/snippet}
{#snippet changesCell(a: A)}{a.changes}{/snippet}

<svelte:head><title>{m.support_title()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.support_title()} description={m.support_description()} />

<DataTable
	rows={data.accesses}
	key={(a) => a.id}
	label={m.support_title()}
	{columns}
	empty={{ title: m.support_none() }}
/>
