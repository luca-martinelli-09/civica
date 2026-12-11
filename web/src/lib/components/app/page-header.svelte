<script lang="ts">
	import type { Snippet } from 'svelte';
	import Crumbs, { type Crumb } from '#lib/components/app/crumbs.svelte';
	import Chip from '#lib/components/app/chip.svelte';

	/** Testata delle pagine: titolo (con il conteggio), descrizione breve e azioni a destra. */
	let {
		title,
		count,
		description,
		back,
		crumbs,
		current,
		children
	}: {
		title: string;
		count?: number;
		description?: string;
		/** «← Elenco» sopra il titolo, nelle pagine di dettaglio e di modifica. */
		back?: { href: string; label: string };
		/** Il percorso fino al genitore; la pagina corrente è `current` o il titolo. */
		crumbs?: Crumb[];
		current?: string;
		children?: Snippet;
	} = $props();
</script>

{#if crumbs ?? back}
	<div class="-mb-2">
		<Crumbs items={crumbs ?? (back ? [back] : [])} current={current ?? title} />
	</div>
{/if}
<header class="flex flex-wrap items-center justify-between gap-3">
	<div class="flex min-w-0 flex-col gap-1">
		<div class="flex items-center gap-3">
			<h1 class="type-page">{title}</h1>
			{#if count !== undefined}<Chip tone="muted" class="tabular-nums">{count}</Chip>{/if}
		</div>
		{#if description}<p class="max-w-3xl text-sm text-muted-foreground">{description}</p>{/if}
	</div>
	{#if children}<div class="flex flex-wrap items-center gap-2">{@render children()}</div>{/if}
</header>
