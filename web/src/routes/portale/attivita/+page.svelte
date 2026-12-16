<script lang="ts">
	import SearchIcon from '@lucide/svelte/icons/search';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { goto } from '$app/navigation';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { cn } from '#lib/utils.js';
	import CatalogCard from './catalog-card.svelte';
	import { catalog, typeIcon, typeLabel } from './catalog.js';
	import type { PageProps } from './$types';

	/**
	 * Attività disponibili: in una griglia le attività aperte alle iscrizioni (aprono l'iscrizione a
	 * passi) e gli spazi o eventi da prenotare (aprono la prenotazione), prima quelli in primo piano,
	 * con i filtri per tipo (`?tipo=`) e la ricerca.
	 */
	let { data }: PageProps = $props();

	const entries = $derived(catalog(data.offers, data.spaces));
	const kinds = $derived([
		...(data.offers.length ? ['corsi'] : []),
		...new Set(data.spaces.map((s) => s.kind))
	]);
	const type = $derived(
		kinds.includes(page.url.searchParams.get('tipo') ?? '')
			? page.url.searchParams.get('tipo')!
			: ''
	);
	const pick = (k: string) => {
		const q = new URLSearchParams(page.url.search); // eslint-disable-line svelte/prefer-svelte-reactivity
		if (k) q.set('tipo', k);
		else q.delete('tipo');
		const s = q.toString();
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve()
		goto(`${resolve('/portale/attivita')}${s ? `?${s}` : ''}`, {
			replace: true,
			reset: false
		});
	};

	let search = $state('');
	const listed = $derived(
		entries.filter(
			(e) =>
				(!type || e.type === type) &&
				`${e.item.name} ${e.item.description ?? ''} ${e.item.where ?? ''}`
					.toLowerCase()
					.includes(search.trim().toLowerCase())
		)
	);
	const pill =
		'flex min-h-10 shrink-0 items-center gap-2 rounded-full border px-4 text-sm font-medium outline-none focus-visible:ring-[3px] focus-visible:ring-ring';
</script>

<svelte:head><title>{m.portal_nav_catalog()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.portal_nav_catalog()} description={m.portal_catalog_description()} />

{#if entries.length === 0}
	<EmptyState title={m.portal_no_offers()} />
{:else}
	<div class="flex flex-col gap-3 lg:flex-row lg:items-center lg:justify-between">
		{#if kinds.length > 1}
			<div role="group" aria-label={m.portal_catalog_filter()} class="tabs-scroll flex gap-2">
				{#each ['', ...kinds] as k (k)}
					{@const Icon = typeIcon(k)}
					<button
						type="button"
						aria-pressed={type === k}
						class={cn(
							pill,
							type === k
								? 'border-primary bg-primary text-primary-foreground'
								: 'bg-card hover:bg-muted'
						)}
						onclick={() => pick(k)}
					>
						{#if k}<Icon class="size-4" aria-hidden="true" />{/if}
						{k ? typeLabel(k) : m.portal_catalog_all()}
					</button>
				{/each}
			</div>
		{/if}
		<div class="relative w-full lg:w-72">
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
	</div>

	{#if listed.length === 0}
		<EmptyState title="" filtered onclear={() => ((search = ''), pick(''))} />
	{:else}
		<ul class="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
			{#each listed as e (e.id)}
				<li><CatalogCard {...e.item} /></li>
			{/each}
		</ul>
	{/if}
{/if}
