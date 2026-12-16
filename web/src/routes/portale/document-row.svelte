<script lang="ts">
	import FileTextIcon from '@lucide/svelte/icons/file-text';
	import RowMenu, { type RowAction } from '#lib/components/app/row-menu.svelte';
	import type { Snippet } from 'svelte';

	/**
	 * La riga di un documento del portale, uguale per quelli emessi e per quelli a scadenza: nome e
	 * dettagli, stato, una sola azione visibile, il resto nel menu ⋯. Le colonne hanno larghezza
	 * fissa, così stati e pulsanti restano incolonnati; nelle card strette lo stato va sotto il nome.
	 */
	let {
		name,
		meta,
		file,
		faded = false,
		status,
		action,
		actions = []
	}: {
		name: string;
		meta?: string;
		/** Il nome del file o il sito del link: si taglia se non ci sta. */
		file?: string | null;
		/** Un documento superato da uno più recente. */
		faded?: boolean;
		status?: Snippet;
		action?: Snippet;
		actions?: RowAction[];
	} = $props();
</script>

<li class="flex items-center gap-3 py-3">
	<span
		class="hidden size-9 shrink-0 items-center justify-center rounded-lg bg-muted text-muted-foreground @lg:flex"
		aria-hidden="true"><FileTextIcon class="size-4" /></span
	>
	<div
		class="flex min-w-0 flex-1 flex-col gap-1.5 @lg:flex-row @lg:items-center @lg:gap-4"
		class:opacity-60={faded}
	>
		<div class="flex min-w-0 flex-1 flex-col gap-0.5">
			<span class="line-clamp-2 font-medium">{name}</span>
			{#if meta || file}
				<span class="flex min-w-0 flex-col text-sm text-muted-foreground @lg:flex-row @lg:gap-1.5">
					{#if meta}<span class="@lg:shrink-0">{meta}</span>{/if}
					{#if meta && file}<span class="hidden @lg:inline" aria-hidden="true">·</span>{/if}
					{#if file}<span class="truncate" title={file}>{file}</span>{/if}
				</span>
			{/if}
		</div>
		{#if status}<span class="flex @lg:w-24">{@render status()}</span>{/if}
	</div>
	<div class="flex shrink-0 items-center justify-end gap-1 @lg:w-36">
		{@render action?.()}
		<!-- il posto del menu resta anche senza voci: i pulsanti non si spostano da una riga all'altra -->
		<span class="flex size-8 items-center justify-center"><RowMenu {name} {actions} /></span>
	</div>
</li>
