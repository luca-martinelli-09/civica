<script lang="ts">
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { alertLabel } from '#lib/components/inventory/loan-labels.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Skeleton } from '#lib/components/ui/skeleton/index.js';
	import { longDate } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Cosa ha avuto la persona e cosa ha ancora: beni, divise, kit. */
	let { person }: { person: string } = $props();

	let loans = $state<Schemas['Loan'][] | null>(null);
	let error = $state<string | null>(null);
	$effect(() => {
		error = null;
		api<Schemas['Loan'][]>(`/asset-loans?person_id=${person}`)
			.then((l) => (loans = l))
			.catch((e) => (error = e instanceof ApiError ? e.message : m.error_internal()));
	});
	type L = Schemas['Loan'];
	const columns: Column<L>[] = [
		{ label: m.inventory_name(), cell: itemCell, primary: true },
		{ label: m.loan_kind(), cell: kindCell },
		{ label: m.inventory_col_period(), cell: periodCell },
		{ label: m.loan_alerts(), cell: alertsCell, has: (l) => l.alerts.length > 0 }
	];
</script>

{#snippet itemCell(l: L)}
	{#if l.asset_id}
		<a
			class="font-medium underline-offset-4 hover:underline"
			href={resolve('/(app)/inventario/[id]', { id: l.asset_id })}
			>{l.item}{l.code ? ` · ${l.code}` : ''}</a
		>
	{:else}
		<span class="font-medium">{l.quantity} × {l.item}</span>
	{/if}
{/snippet}
{#snippet kindCell(l: L)}{l.kind_label}{/snippet}
{#snippet periodCell(l: L)}
	{longDate(l.starts_on)} – {l.returned_on ? longDate(l.returned_on) : m.inventory_still_out()}
{/snippet}
{#snippet alertsCell(l: L)}
	<span class="flex flex-wrap gap-1">
		{#each l.alerts as a (a)}<Badge variant="destructive">{alertLabel[a]?.()}</Badge>{/each}
	</span>
{/snippet}

<PageSection bare title={m.loan_person_title()}>
	{#if error}
		<ErrorAlert message={error} />
	{:else if loans === null}
		<Skeleton class="h-16 w-full" />
	{:else}
		<DataTable
			rows={loans}
			key={(l) => l.id}
			label={m.loan_person_title()}
			{columns}
			empty={{ title: m.loan_person_empty() }}
		/>
	{/if}
</PageSection>
