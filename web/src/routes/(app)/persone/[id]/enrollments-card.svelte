<script lang="ts">
	import { resolve } from '$app/paths';
	import type { Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { enrollmentStatus } from '../../offerte/status.js';

	/** Le iscrizioni della persona alle offerte, ognuna verso la sua offerta. */
	let { enrollments }: { enrollments: Schemas['PersonEnrollment'][] } = $props();
	type E = Schemas['PersonEnrollment'];
	const CLOSED = ['withdrawn', 'rejected', 'transferred', 'completed'];
	const columns: Column<E>[] = [
		{ label: m.enrolled_offer(), cell: offerCell, primary: true },
		{ label: m.pay_col_date(), cell: dateCell },
		{
			label: m.enrolled_category(),
			cell: categoryCell,
			from: 'lg',
			has: (e) => !!e.participant_category
		},
		{ label: m.enrolled_status(), cell: statusCell, end: true }
	];
</script>

{#snippet offerCell(e: E)}
	<a
		class="font-medium underline-offset-4 hover:underline"
		href={resolve('/(app)/offerte/[id]', { id: e.offer_id })}>{e.offer_name}</a
	>
{/snippet}
{#snippet dateCell(e: E)}<span class="tabular-nums">{date(e.created_at)}</span>{/snippet}
{#snippet categoryCell(e: E)}{e.participant_category ?? '—'}{/snippet}
{#snippet statusCell(e: E)}
	<Badge variant={e.status === 'active' ? 'secondary' : 'outline'}>
		{enrollmentStatus[e.status]?.() ?? e.status}
	</Badge>
{/snippet}

<PageSection bare title={m.person_enrollments_title()}>
	<DataTable
		rows={enrollments}
		key={(e) => e.id}
		label={m.person_enrollments_title()}
		{columns}
		muted={(e) => CLOSED.includes(e.status)}
	/>
</PageSection>
