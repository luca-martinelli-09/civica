<script lang="ts">
	import type { Snippet } from 'svelte';
	import * as Card from '#lib/components/ui/card/index.js';
	import { cn } from '#lib/utils.js';

	/**
	 * Una sezione di un modulo: una card col titolo dentro, l'eventuale «Aggiungi…» in testa e i
	 * campi su due colonne (una sul telefono). Un campo largo prende `md:col-span-2`.
	 */
	let {
		title,
		description,
		action,
		columns = 2,
		children
	}: {
		title: string;
		description?: string;
		/** «Aggiungi…» e simili, in testa alla card. */
		action?: Snippet;
		columns?: 1 | 2;
		children: Snippet;
	} = $props();
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{title}</h2></Card.Title>
		{#if description}<Card.Description>{description}</Card.Description>{/if}
		{#if action}<Card.Action class="flex items-center gap-2">{@render action()}</Card.Action>{/if}
	</Card.Header>
	<Card.Content
		class={cn('grid gap-4', columns === 2 ? 'md:grid-cols-2' : 'grid-cols-1')}
		data-slot="form-section-fields"
	>
		{@render children()}
	</Card.Content>
</Card.Root>
