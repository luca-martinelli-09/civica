<script lang="ts">
	import CalendarPlusIcon from '@lucide/svelte/icons/calendar-plus';
	import { resolve } from '$app/paths';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { bookingOpen } from '#lib/booking.js';
	import { m } from '#lib/paraglide/messages.js';
	import BookingCard from '../booking-card.svelte';
	import { shown } from '../famiglia.svelte.js';
	import type { PageProps } from './$types';

	/** Le prenotazioni della famiglia: in programma, passate e annullate; ognuna apre il dettaglio. */
	let { data }: PageProps = $props();

	const ids = $derived(new Set(shown(data.family).map((p) => p.id)));
	const many = $derived(ids.size > 1);
	const now = Date.now();
	const mine = $derived(data.bookings.filter((b) => ids.has(b.person_id)));
	const ended = (b: (typeof mine)[number]) => Date.parse(b.ends_at) <= now;
	const upcoming = $derived(
		mine
			.filter((b) => bookingOpen(b.status) && !ended(b))
			.sort((a, b) => a.starts_at.localeCompare(b.starts_at))
	);
	const recent = (list: typeof mine) => list.sort((a, b) => b.starts_at.localeCompare(a.starts_at));
	const past = $derived(
		recent(mine.filter((b) => !['cancelled', 'rejected'].includes(b.status) && ended(b)))
	);
	const closed = $derived(recent(mine.filter((b) => ['cancelled', 'rejected'].includes(b.status))));
</script>

<svelte:head><title>{m.portal_bookings_title()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.portal_bookings_title()} description={m.portal_bookings_description()}>
	<Button href={resolve('/portale/prenota')}>
		<CalendarPlusIcon data-icon="inline-start" />
		{m.booking_nav()}
	</Button>
</PageHeader>

<PageSection title={m.portal_bookings_upcoming()} count={upcoming.length}>
	{#if upcoming.length === 0}
		<EmptyState
			title={m.portal_bookings_none()}
			description={m.portal_bookings_none_hint()}
			icon={CalendarPlusIcon}
		>
			{#snippet action()}
				<Button href={resolve('/portale/prenota')}>{m.booking_title()}</Button>
			{/snippet}
		</EmptyState>
	{:else}
		<ul class="grid gap-3 sm:grid-cols-2">
			{#each upcoming as b (b.id)}<li><BookingCard {b} {many} /></li>{/each}
		</ul>
	{/if}
</PageSection>

{#if past.length}
	<PageSection title={m.portal_bookings_past()} count={past.length}>
		<ul class="grid gap-3 sm:grid-cols-2">
			{#each past as b (b.id)}<li><BookingCard {b} {many} /></li>{/each}
		</ul>
	</PageSection>
{/if}

{#if closed.length}
	<PageSection title={m.portal_bookings_closed()} count={closed.length}>
		<ul class="grid gap-3 sm:grid-cols-2">
			{#each closed as b (b.id)}<li><BookingCard {b} {many} /></li>{/each}
		</ul>
	</PageSection>
{/if}
