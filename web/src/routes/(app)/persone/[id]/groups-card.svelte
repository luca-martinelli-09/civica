<script lang="ts">
	import { resolve } from '$app/paths';
	import type { Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';

	let { groups }: { groups: Schemas['GroupMember'][] } = $props();
	type G = Schemas['GroupMember'];
	const columns: Column<G>[] = [
		{ label: m.groups_change_to(), cell: groupCell, primary: true },
		{
			label: m.groups_position(),
			cell: positionCell,
			has: (g) => !!(g.position_label ?? g.position)
		},
		{ label: m.staff_period(), cell: periodCell }
	];
</script>

{#snippet groupCell(g: G)}
	<a
		class="font-medium underline-offset-4 hover:underline"
		href={resolve('/(app)/gruppi/[id]', { id: g.standing_group_id })}>{g.group_name}</a
	>
{/snippet}
{#snippet positionCell(g: G)}{g.position_label ?? g.position ?? '—'}{/snippet}
{#snippet periodCell(g: G)}
	{m.groups_since({ date: date(g.valid_from) })}
	{#if g.valid_to}{m.groups_to({ date: date(g.valid_to) })}{/if}
{/snippet}

<PageSection bare title={m.person_groups_title()}>
	<DataTable
		rows={groups}
		key={(g) => g.id}
		label={m.person_groups_title()}
		{columns}
		muted={(g) => !!g.valid_to}
		empty={{ title: m.person_groups_empty() }}
	/>
</PageSection>
