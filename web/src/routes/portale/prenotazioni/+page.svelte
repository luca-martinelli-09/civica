<script lang="ts">
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import { resolve } from '$app/paths';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { bookingOpen, spaceKinds } from '#lib/booking.js';
	import { m } from '#lib/paraglide/messages.js';
	import { cn } from '#lib/utils.js';
	import BookingCard from '../booking-card.svelte';
	import { shown } from '../famiglia.svelte.js';
	import FoldSection from '../fold-section.svelte';
	import type { PageProps } from './$types';

	/**
	 * Le prenotazioni in una pagina: in cima quelle in programma della famiglia, sotto gli spazi da
	 * prenotare (ognuno apre la prenotazione a passi), in fondo, chiuse, passate e annullate.
	 */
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

	let kind = $state('');
	const kinds = $derived([...new Set(data.spaces.map((s) => s.kind))]);
	const listed = $derived(data.spaces.filter((s) => !kind || s.kind === kind));
	const GRID = 'grid gap-3 sm:grid-cols-2 lg:grid-cols-3';
</script>

<svelte:head><title>{m.portal_nav_bookings()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.portal_nav_bookings()} description={m.portal_bookings_page_description()} />

<PageSection title={m.portal_bookings_upcoming()} count={upcoming.length} bare>
	{#if upcoming.length === 0}
		<p class="rounded-xl bg-card px-5 py-3 text-sm ring-1 ring-foreground/10">
			{m.portal_bookings_none()}
		</p>
	{:else}
		<ul class={GRID}>
			{#each upcoming as b (b.id)}<li><BookingCard {b} {many} /></li>{/each}
		</ul>
	{/if}
</PageSection>

<section id="prenota" class="flex scroll-mt-20 flex-col gap-3">
	<h2 class="type-section">{m.booking_title()}</h2>
	{#if data.spaces.length === 0}
		<EmptyState title={m.booking_no_spaces()} />
	{:else}
		{#if kinds.length > 1}
			<div role="group" aria-label={m.space_kind()} class="tabs-scroll flex gap-2">
				{#each ['', ...kinds] as k (k)}
					<button
						type="button"
						aria-pressed={kind === k}
						class={cn(
							'flex min-h-11 shrink-0 items-center rounded-full border px-4 text-sm font-medium outline-none focus-visible:ring-[3px] focus-visible:ring-ring',
							kind === k
								? 'border-primary bg-primary text-primary-foreground'
								: 'bg-card hover:bg-muted'
						)}
						onclick={() => (kind = k)}
					>
						{k ? (spaceKinds[k]?.() ?? k) : m.portal_family_all()}
					</button>
				{/each}
			</div>
		{/if}
		<ul class={GRID}>
			{#each listed as s (s.id)}
				<li>
					<a
						href="{resolve('/portale/prenota')}?{new URLSearchParams({ spazio: s.code })}"
						class="flex h-full items-center gap-3 rounded-xl bg-card p-4 ring-1 ring-foreground/10 outline-none hover:bg-muted/40 focus-visible:ring-[3px] focus-visible:ring-ring"
					>
						<span class="flex min-w-0 flex-1 flex-col gap-1">
							<span class="font-semibold">{s.name}</span>
							<span class="text-sm text-muted-foreground">
								{[spaceKinds[s.kind]?.(), s.location].filter(Boolean).join(' · ')}
							</span>
							{#if s.description}<span class="line-clamp-2 text-sm">{s.description}</span>{/if}
						</span>
						<ChevronRightIcon class="shrink-0 text-muted-foreground" aria-hidden="true" />
					</a>
				</li>
			{/each}
		</ul>
	{/if}
</section>

{#if past.length}
	<FoldSection title={m.portal_bookings_past()} count={past.length}>
		<ul class={GRID}>
			{#each past as b (b.id)}<li><BookingCard {b} {many} /></li>{/each}
		</ul>
	</FoldSection>
{/if}

{#if closed.length}
	<FoldSection title={m.portal_bookings_closed()} count={closed.length}>
		<ul class={GRID}>
			{#each closed as b (b.id)}<li><BookingCard {b} {many} /></li>{/each}
		</ul>
	</FoldSection>
{/if}
