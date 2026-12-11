<script lang="ts">
	import type { Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';

	/** I carnet e gli abbonamenti della persona, con gli ingressi usati. */
	let { passes }: { passes: Schemas['Pass'][] } = $props();
	type P = Schemas['Pass'];
	const today = new Date().toLocaleDateString('sv');
	const columns: Column<P>[] = [
		{ label: m.enrolled_offer(), cell: offerCell, primary: true },
		{ label: m.cards_validity(), cell: validityCell },
		{ label: m.pass_units(), cell: unitsCell }
	];
</script>

{#snippet offerCell(p: P)}<span class="font-medium">{p.offer_name}</span>{/snippet}
{#snippet validityCell(p: P)}
	<span class="tabular-nums">{date(p.valid_from)} – {date(p.valid_to)}</span>
{/snippet}
{#snippet unitsCell(p: P)}
	{p.units_total === null || p.units_total === undefined
		? m.person_pass_used({ used: p.used })
		: m.person_pass_left({ left: p.remaining ?? 0, total: p.units_total })}
{/snippet}

<PageSection bare title={m.person_passes_title()}>
	<DataTable
		rows={passes}
		key={(p) => p.id}
		label={m.person_passes_title()}
		{columns}
		muted={(p) => p.valid_to < today}
	/>
</PageSection>
