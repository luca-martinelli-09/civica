<script lang="ts">
	import type { Snippet } from 'svelte';
	import { cn } from '#lib/utils.js';

	/**
	 * Una sezione della pagina al posto di una card: titolo, descrizione e azione in testa, il
	 * contenuto sotto, una linea a separarla dalla successiva. Le card restano per gli oggetti
	 * a sé (un elemento di un elenco, un riquadro con un modulo).
	 */
	let {
		title,
		description,
		action,
		children,
		class: className
	}: {
		title: string;
		description?: Snippet;
		action?: Snippet;
		children?: Snippet;
		class?: string;
	} = $props();
</script>

<section class={cn('flex min-w-0 flex-col gap-4 border-b pb-6', className)}>
	<header class="flex flex-wrap items-start justify-between gap-x-4 gap-y-2">
		<div class="flex min-w-0 flex-col gap-1">
			<h2 class="type-section">{title}</h2>
			{#if description}<p class="text-sm text-muted-foreground">{@render description()}</p>{/if}
		</div>
		{#if action}<div class="flex shrink-0 items-center gap-2">{@render action()}</div>{/if}
	</header>
	{#if children}<div class="flex min-w-0 flex-col gap-5">{@render children()}</div>{/if}
</section>
