<script lang="ts" generics="T">
	import type { Snippet } from 'svelte';

	/**
	 * La stessa lista di una tabella, a schede, sotto `md`: la tabella accanto si nasconde con
	 * `hidden md:block`, così sul telefono niente scorrimento laterale.
	 */
	let {
		items,
		key,
		item,
		label
	}: {
		items: T[];
		key: (item: T) => string;
		/** Il contenuto di una scheda. */
		item: Snippet<[T]>;
		label?: string;
	} = $props();
</script>

<ul class="flex flex-col gap-2 md:hidden" aria-label={label}>
	{#each items as it (key(it))}
		<li class="flex items-start gap-2 rounded-xl border bg-card p-3 text-sm">{@render item(it)}</li>
	{/each}
</ul>
