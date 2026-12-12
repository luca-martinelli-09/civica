<script lang="ts">
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import SearchIcon from '@lucide/svelte/icons/search';
	import { resolve } from '$app/paths';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { longDate } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import type { PageProps } from './$types';

	/** Le attività aperte alle iscrizioni online, come card; ognuna apre l'iscrizione a passi. */
	let { data }: PageProps = $props();

	let search = $state('');
	const found = $derived(
		data.offers.filter((o) =>
			`${o.name} ${o.description ?? ''}`.toLowerCase().includes(search.trim().toLowerCase())
		)
	);
	const period = (o: (typeof data.offers)[number]) =>
		o.starts_on && o.ends_on
			? m.portal_offer_period({ from: longDate(o.starts_on), to: longDate(o.ends_on) })
			: o.starts_on
				? m.portal_offer_from({ date: longDate(o.starts_on) })
				: '';
</script>

<svelte:head><title>{m.portal_enroll_title()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.portal_enroll_title()} description={m.portal_enroll_description()}>
	<Button variant="outline" href={resolve('/portale/iscrizioni')}
		>{m.portal_enrollments_title()}</Button
	>
</PageHeader>

{#if data.offers.length === 0}
	<EmptyState title={m.portal_no_offers()} />
{:else}
	{#if data.offers.length > 4}
		<div class="relative">
			<SearchIcon
				class="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground"
				aria-hidden="true"
			/>
			<Input
				type="search"
				class="h-11 bg-card pl-9"
				aria-label={m.portal_offer_search()}
				placeholder={m.portal_offer_search()}
				bind:value={search}
			/>
		</div>
	{/if}
	{#if found.length === 0}
		<EmptyState title="" filtered onclear={() => (search = '')} />
	{:else}
		<ul class="grid gap-3 sm:grid-cols-2">
			{#each found as o (o.id)}
				<li>
					<a
						href={resolve('/portale/iscrizione/[id]', { id: o.id })}
						class="flex h-full items-center gap-3 rounded-xl bg-card p-4 ring-1 ring-foreground/10 outline-none hover:bg-muted/40 focus-visible:ring-[3px] focus-visible:ring-ring"
					>
						<span class="flex min-w-0 flex-1 flex-col gap-1">
							<span class="font-semibold">{o.name}</span>
							<span class="text-sm text-muted-foreground">
								{[
									period(o),
									o.base_cents ? m.portal_offer_price({ amount: money(o.base_cents) }) : ''
								]
									.filter(Boolean)
									.join(' · ')}
							</span>
							{#if o.description}
								<span class="line-clamp-2 text-sm">{o.description}</span>
							{/if}
						</span>
						<ChevronRightIcon class="shrink-0 text-muted-foreground" aria-hidden="true" />
					</a>
				</li>
			{/each}
		</ul>
	{/if}
{/if}
