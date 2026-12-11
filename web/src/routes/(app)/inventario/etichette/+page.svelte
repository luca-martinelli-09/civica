<script lang="ts">
	import Crumbs from '#lib/components/app/crumbs.svelte';
	import { resolve } from '$app/paths';
	import PrinterIcon from '@lucide/svelte/icons/printer';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Etichette col QR da stampare su un foglio A4 (3 per riga) e attaccare ai beni. */
	let { data }: PageProps = $props();
</script>

<svelte:head><title>{m.inventory_labels()} · {m.app_name()}</title></svelte:head>

<header class="flex flex-wrap items-end justify-between gap-3 print:hidden">
	<div class="flex flex-col gap-1">
		<Crumbs
			items={[{ label: m.inventory_title(), href: resolve('/(app)/inventario') }]}
			current={m.inventory_labels()}
		/>
		<h1 class="type-page">{m.inventory_labels()}</h1>
		<p class="text-muted-foreground">
			{data.location
				? m.inventory_labels_location({ location: data.location, count: data.labels.length })
				: m.inventory_labels_all({ count: data.labels.length })}
		</p>
	</div>
	<Button onclick={() => print()}>
		<PrinterIcon data-icon="inline-start" />
		{m.inventory_print()}
	</Button>
</header>

<ul class="grid grid-cols-3 gap-2 bg-white text-black print:gap-0">
	{#each data.labels as l (l.code)}
		<li class="flex break-inside-avoid items-center gap-2 border border-dashed p-2">
			<!-- eslint-disable-next-line svelte/no-at-html-tags -- SVG del QR generato dal server, senza testo dell'utente -->
			<div class="size-20 shrink-0 [&_svg]:size-full">{@html l.qr_svg}</div>
			<span class="flex min-w-0 flex-col">
				<span class="font-mono text-sm font-semibold">{l.code}</span>
				<span class="truncate text-xs">{l.name}</span>
			</span>
		</li>
	{/each}
</ul>
