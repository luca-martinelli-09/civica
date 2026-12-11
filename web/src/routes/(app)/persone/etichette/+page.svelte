<script lang="ts">
	import Crumbs from '#lib/components/app/crumbs.svelte';
	import { resolve } from '$app/paths';
	import PrinterIcon from '@lucide/svelte/icons/printer';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Etichette degli indirizzi su un foglio A4 da 3 × 8 (70 × 37 mm), con la ricerca dell'elenco. */
	let { data }: PageProps = $props();
</script>

<svelte:head><title>{m.people_labels()} · {m.app_name()}</title></svelte:head>

<header class="flex flex-wrap items-end justify-between gap-3 print:hidden">
	<div class="flex flex-col gap-1">
		<Crumbs
			items={[{ label: m.nav_parties(), href: `${resolve('/(app)/anagrafica')}?tipo=persone` }]}
			current={m.people_labels()}
		/>
		<h1 class="type-page">{m.people_labels()}</h1>
		<p class="text-muted-foreground">
			{data.q
				? m.people_labels_search({ q: data.q, count: data.labels.length })
				: m.people_labels_all({ count: data.labels.length })}
		</p>
	</div>
	<Button onclick={() => print()} disabled={data.labels.length === 0}>
		<PrinterIcon data-icon="inline-start" />
		{m.inventory_print()}
	</Button>
</header>

<ul class="grid w-[210mm] max-w-full grid-cols-3 bg-white text-black">
	{#each data.labels as l (l.id)}
		<li
			class="flex h-[37mm] break-inside-avoid flex-col justify-center overflow-hidden border border-dashed px-[5mm] text-sm leading-snug print:border-0"
		>
			<span class="truncate font-semibold">{l.name}</span>
			<span class="truncate">{l.street}</span>
			<span class="truncate">{l.place}</span>
			{#if l.country}<span>{l.country}</span>{/if}
		</li>
	{/each}
</ul>
