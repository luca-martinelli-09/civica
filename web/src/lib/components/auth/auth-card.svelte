<script lang="ts">
	import type { Snippet } from 'svelte';
	import * as Card from '#lib/components/ui/card/index.js';
	import { m } from '#lib/paraglide/messages.js';

	let {
		title,
		description,
		wide = false,
		children,
		footer
	}: {
		title: string;
		description?: string;
		/** Per i moduli con campi affiancati. */
		wide?: boolean;
		children: Snippet;
		footer?: Snippet;
	} = $props();
</script>

<svelte:head>
	<title>{title} · {m.app_name()}</title>
</svelte:head>

<main class="flex min-h-svh items-center justify-center p-4">
	<Card.Root class={['w-full', wide ? 'max-w-lg' : 'max-w-sm']}>
		<Card.Header>
			<Card.Title><h1>{title}</h1></Card.Title>
			{#if description}<Card.Description>{description}</Card.Description>{/if}
		</Card.Header>
		<Card.Content>{@render children()}</Card.Content>
		{#if footer}<Card.Footer class="flex-col gap-3">{@render footer()}</Card.Footer>{/if}
	</Card.Root>
</main>
