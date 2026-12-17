<script lang="ts">
	import { cn } from '#lib/utils.js';

	/**
	 * Un testo formattato (informativa, avviso). L'HTML arriva dall'API già ripulito
	 * (`src/rich_text.rs`): solo i tag dell'editor, mai script né attributi.
	 */
	let { html, class: className }: { html: string; class?: string } = $props();
</script>

<!-- eslint-disable-next-line svelte/no-at-html-tags -- ripulito dal server, vedi sopra -->
<div class={cn('rich-text text-sm leading-relaxed', className)}>{@html html}</div>
