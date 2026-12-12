<script lang="ts">
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import { resolve } from '$app/paths';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { cn } from '#lib/utils.js';
	import { bookingOpen, spaceKinds } from '#lib/booking.js';
	import BookingCard from '../booking-card.svelte';
	import PortalBooking from './portal-booking.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/**
	 * Prenotazione dal portale: senza `?spazio=` gli spazi in card e le prossime prenotazioni; con
	 * `?spazio=` (anche il link che copia la segreteria) la prenotazione di quello spazio, a passi.
	 */
	let { data }: PageProps = $props();
	const chosen = $derived(data.only ? data.spaces[0] : undefined);
	let kind = $state('');
	const kinds = $derived([...new Set(data.spaces.map((s) => s.kind))]);
	const listed = $derived(data.spaces.filter((s) => !kind || s.kind === kind));
	const upcoming = $derived(data.bookings.filter((b) => bookingOpen(b.status)));
</script>

<svelte:head><title>{m.booking_title()} · {data.site.name}</title></svelte:head>

{#if chosen}
	<PageHeader
		title={chosen.name}
		description={[spaceKinds[chosen.kind]?.(), chosen.location].filter(Boolean).join(' · ')}
		crumbs={[{ label: m.booking_title(), href: resolve('/portale/prenota') }]}
	/>
	{#if chosen.description}
		<p class="text-sm whitespace-pre-line">{chosen.description}</p>
	{/if}
	{#key chosen.id}
		<PortalBooking space={chosen} family={data.family} />
	{/key}
{:else}
	<PageHeader title={m.booking_title()} description={m.booking_description()} />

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
		<ul class="grid gap-3 sm:grid-cols-2">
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

	<PageSection title={m.booking_mine()} count={upcoming.length}>
		{#snippet action()}
			<Button variant="outline" size="sm" href={resolve('/portale/prenotazioni')}
				>{m.portal_all_bookings_link()}</Button
			>
		{/snippet}
		{#if upcoming.length === 0}
			<EmptyState title={m.booking_none()} />
		{:else}
			<ul class="grid gap-3 sm:grid-cols-2">
				{#each upcoming.slice(0, 4) as b (b.id)}
					<li><BookingCard {b} many={data.family.length > 1} /></li>
				{/each}
			</ul>
		{/if}
	</PageSection>
{/if}
