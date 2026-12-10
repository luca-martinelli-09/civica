<script lang="ts">
	import type { Snippet } from 'svelte';
	import BackLink from '#lib/components/app/back-link.svelte';
	import Chip from '#lib/components/app/chip.svelte';

	/** Testata delle pagine: titolo (con il conteggio), descrizione breve e azioni a destra. */
	let {
		title,
		count,
		description,
		back,
		children
	}: {
		title: string;
		count?: number;
		description?: string;
		/** «← Elenco» sopra il titolo, nelle pagine di dettaglio e di modifica. */
		back?: { href: string; label: string };
		children?: Snippet;
	} = $props();
</script>

<header class="flex flex-wrap items-center justify-between gap-3">
	<div class="flex min-w-0 flex-col gap-1">
		{#if back}<BackLink href={back.href} label={back.label} />{/if}
		<div class="flex items-center gap-3">
			<h1 class="text-2xl leading-tight font-semibold tracking-tight">{title}</h1>
			{#if count !== undefined}<Chip tone="muted" class="tabular-nums">{count}</Chip>{/if}
		</div>
		{#if description}<p class="max-w-3xl text-sm text-muted-foreground">{description}</p>{/if}
	</div>
	{#if children}<div class="flex flex-wrap items-center gap-2">{@render children()}</div>{/if}
</header>
