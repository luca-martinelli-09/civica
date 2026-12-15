<script lang="ts">
	import BuildingIcon from '@lucide/svelte/icons/building-2';
	import CarIcon from '@lucide/svelte/icons/car';
	import DoorOpenIcon from '@lucide/svelte/icons/door-open';
	import GraduationCapIcon from '@lucide/svelte/icons/graduation-cap';
	import LandmarkIcon from '@lucide/svelte/icons/landmark';
	import MapIcon from '@lucide/svelte/icons/map';
	import SearchIcon from '@lucide/svelte/icons/search';
	import ShapesIcon from '@lucide/svelte/icons/shapes';
	import TicketIcon from '@lucide/svelte/icons/ticket';
	import TrophyIcon from '@lucide/svelte/icons/trophy';
	import UtensilsIcon from '@lucide/svelte/icons/utensils';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { goto } from '$app/navigation';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { Input } from '#lib/components/ui/input/index.js';
	import { spaceKinds } from '#lib/booking.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { cn } from '#lib/utils.js';
	import CatalogCard from './catalog-card.svelte';
	import type { PageProps } from './$types';

	/**
	 * Attività disponibili: in una griglia le attività aperte alle iscrizioni (aprono l'iscrizione a
	 * passi) e gli spazi o eventi da prenotare (aprono la prenotazione), con i filtri per tipo
	 * (`?tipo=`) e la ricerca.
	 */
	let { data }: PageProps = $props();

	const kindIcons: Record<string, typeof TicketIcon> = {
		room: DoorOpenIcon,
		court: TrophyIcon,
		museum: LandmarkIcon,
		tour: MapIcon,
		event: TicketIcon,
		parking: CarIcon,
		restaurant: UtensilsIcon,
		other: ShapesIcon
	};
	const kindTints: Record<string, string> = {
		event: 'var(--chart-2)',
		room: 'var(--chart-4)',
		court: 'var(--chart-4)',
		tour: 'var(--chart-5)',
		museum: 'var(--chart-1)'
	};

	type Entry = {
		id: string;
		type: string;
		href: string;
		name: string;
		description?: string | null;
		when?: string;
		where?: string | null;
		price?: string;
	};
	const entries = $derived<Entry[]>([
		...data.offers.map((o) => ({
			id: o.id,
			type: 'corsi',
			href: resolve('/portale/iscrizione/[id]', { id: o.id }),
			name: o.name,
			description: o.description,
			when:
				o.starts_on && o.ends_on
					? m.portal_offer_period({ from: date(o.starts_on), to: date(o.ends_on) })
					: o.starts_on
						? m.portal_offer_from({ date: date(o.starts_on) })
						: undefined,
			price: o.base_cents ? m.portal_offer_price({ amount: money(o.base_cents) }) : undefined
		})),
		...data.spaces.map((s) => ({
			id: s.id,
			type: s.kind,
			href: `${resolve('/portale/prenota')}?${new URLSearchParams({ spazio: s.code })}`,
			name: s.name,
			description: s.description,
			where: s.location
		}))
	]);

	const kinds = $derived([
		...(data.offers.length ? ['corsi'] : []),
		...new Set(data.spaces.map((s) => s.kind))
	]);
	const label = (k: string) =>
		k === 'corsi' ? m.portal_catalog_courses() : (spaceKinds[k]?.() ?? k);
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
				`${e.name} ${e.description ?? ''} ${e.where ?? ''}`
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
					{@const Icon = k === 'corsi' ? GraduationCapIcon : k ? kindIcons[k] : BuildingIcon}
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
						{k ? label(k) : m.portal_catalog_all()}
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
				<li>
					<CatalogCard
						href={e.href}
						kind={label(e.type)}
						tint={e.type === 'corsi' ? 'var(--chart-3)' : (kindTints[e.type] ?? 'var(--chart-1)')}
						icon={e.type === 'corsi' ? GraduationCapIcon : (kindIcons[e.type] ?? ShapesIcon)}
						name={e.name}
						description={e.description}
						when={e.when}
						where={e.where}
						price={e.price}
						action={e.type === 'corsi' ? m.portal_enroll_action() : m.portal_book_action()}
					/>
				</li>
			{/each}
		</ul>
	{/if}
{/if}
