<script lang="ts">
	import type { Snippet } from 'svelte';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * «In primo piano»: una fascia da bordo a bordo, incassata rispetto alla pagina, che stacca gli
	 * annunci dell'ente dal resto. Va messa fra i figli diretti di #contenuto; subito sotto la
	 * testata le si attacca e usa la sua linea.
	 */
	let { children }: { children: Snippet } = $props();
</script>

<section
	data-bleed
	class="-mx-4 flex flex-col gap-3 border-y bg-surface-list px-(--portal-bleed) pt-5 pb-6 sm:-mx-6 [[data-bleed]+&]:-mt-6 [[data-bleed]+&]:border-t-0"
	aria-labelledby="in-primo-piano"
>
	<h2 id="in-primo-piano" class="text-lg font-semibold">{m.portal_featured()}</h2>
	{@render children()}
</section>
