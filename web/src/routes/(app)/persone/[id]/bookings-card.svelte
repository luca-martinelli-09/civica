<script lang="ts">
	import { resolve } from '$app/paths';
	import type { Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { bookingStatus } from '#lib/booking.js';
	import { date, time } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

	/** Le prenotazioni della persona nel periodo caricato; ognuna porta al suo giorno nell'elenco. */
	let { bookings }: { bookings: Schemas['Booking'][] } = $props();
	type B = Schemas['Booking'];
	const when = (b: B) => `${date(b.starts_at)} · ${time(b.starts_at)}–${time(b.ends_at)}`;
	const href = (b: B) => resolve('/(app)/prenotazioni/[id]', { id: b.id });
	const columns: Column<B>[] = [
		{
			label: m.person_bookings_when(),
			cell: whenCell,
			primary: true,
			sort: 'quando',
			value: (b) => b.starts_at
		},
		{ label: m.booking_space(), cell: spaceCell },
		{ label: m.bookings_filter_status(), cell: statusCell },
		{ label: m.fee_amount(), cell: amountCell, right: true, end: true }
	];
</script>

{#snippet whenCell(b: B)}
	<a class="font-medium underline-offset-4 hover:underline" href={href(b)}>{when(b)}</a>
{/snippet}
{#snippet spaceCell(b: B)}{b.space_name}{/snippet}
{#snippet statusCell(b: B)}
	<Badge variant={b.status === 'confirmed' ? 'secondary' : 'outline'}>
		{bookingStatus[b.status]?.() ?? b.status}
	</Badge>
{/snippet}
{#snippet amountCell(b: B)}
	{b.amount_cents
		? `${money(b.amount_cents)} · ${b.paid ? m.booking_share_paid() : m.booking_share_due()}`
		: '—'}
{/snippet}

<PageSection bare title={m.bookings_title()}>
	{#snippet description()}{m.person_bookings_hint()}{/snippet}
	<DataTable
		rows={bookings}
		key={(b) => b.id}
		label={m.bookings_title()}
		{columns}
		defaultSort="-quando"
	/>
</PageSection>
