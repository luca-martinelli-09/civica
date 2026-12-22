<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { resolve } from '$app/paths';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PrinterIcon from '@lucide/svelte/icons/printer';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Etichette col QR da stampare su un foglio A4 (3 per riga) e attaccare ai beni. */
	let { data }: PageProps = $props();
</script>

<svelte:head><title>{m.inventory_labels()} · {data.site.name}</title></svelte:head>

<!-- stesso intervallo del contenuto (gap-6), nascosto in stampa -->
<div class="flex flex-col gap-6 print:hidden">
	<PageHeader
		title={m.inventory_labels()}
		description={data.location
			? m.inventory_labels_location({ location: data.location, count: data.labels.length })
			: m.inventory_labels_all({ count: data.labels.length })}
		crumbs={[{ label: m.inventory_title(), href: resolve('/(app)/inventario') }]}
	>
		{#if data.labels.length}
			<Button onclick={() => print()}>
				<PrinterIcon data-icon="inline-start" />
				{m.inventory_print()}
			</Button>
		{/if}
	</PageHeader>
	{#if !data.labels.length}<EmptyState title={m.inventory_empty_title()} />{/if}
</div>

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
