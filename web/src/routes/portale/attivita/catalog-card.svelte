<script lang="ts">
	import CalendarIcon from '@lucide/svelte/icons/calendar';
	import MapPinIcon from '@lucide/svelte/icons/map-pin';
	import StarIcon from '@lucide/svelte/icons/star';
	import Chip from '#lib/components/app/chip.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import type { CatalogItem } from './catalog.js';

	/**
	 * Una voce del catalogo: in alto la fascia del suo tipo (colore e icona: le attività non hanno
	 * una foto), sotto nome, descrizione, quando o dove, e in fondo il prezzo e l'azione.
	 */
	let {
		href,
		kind,
		tint,
		icon: Icon,
		name,
		description,
		when,
		where,
		price,
		action,
		featured
	}: CatalogItem = $props();
</script>

<!-- eslint-disable svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() (nav.ts o chi chiama) -->
<a
	{href}
	class="group flex h-full flex-col overflow-hidden rounded-xl bg-card ring-1 ring-foreground/10 outline-none hover:ring-foreground/20 focus-visible:ring-[3px] focus-visible:ring-ring"
>
	<span
		class="relative flex h-16 items-center justify-center sm:h-24"
		style="background-color: color-mix(in oklab, {tint} 55%, var(--card))"
		aria-hidden="true"
	>
		<Icon class="size-10 text-stone-900/55 transition-transform group-hover:scale-105" />
	</span>
	<span class="flex flex-1 flex-col gap-2 p-4">
		<span class="flex flex-wrap gap-1.5">
			<Chip tone="muted">{kind}</Chip>
			{#if featured}<Chip><StarIcon aria-hidden="true" />{m.portal_featured()}</Chip>{/if}
		</span>
		<span class="leading-snug font-semibold">{name}</span>
		{#if description}
			<span class="line-clamp-2 text-sm text-muted-foreground">{description}</span>
		{/if}
		{#if when}
			<span class="flex items-center gap-1.5 text-sm first-letter:uppercase">
				<CalendarIcon class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
				{when}
			</span>
		{/if}
		{#if where}
			<span class="flex items-center gap-1.5 text-sm">
				<MapPinIcon class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
				{where}
			</span>
		{/if}
		<span class="mt-auto flex items-center justify-between gap-3 pt-2">
			<span class="font-semibold tabular-nums">{price ?? ''}</span>
			<span
				class="inline-flex h-9 items-center rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground group-hover:bg-primary/90"
				>{action}</span
			>
		</span>
	</span>
</a>
<!-- eslint-enable svelte/no-navigation-without-resolve -->
