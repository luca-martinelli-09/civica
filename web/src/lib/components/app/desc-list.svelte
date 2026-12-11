<script lang="ts">
	/**
	 * Coppie etichetta e valore allineate, dentro una card: i dati di una scheda. Un valore vuoto
	 * si mostra «—».
	 */
	let {
		items,
		columns = 1
	}: {
		items: { label: string; value?: string | number | null; href?: string }[];
		/** Due colonne di coppie da tablet in su, per le card larghe. */
		columns?: 1 | 2;
	} = $props();
</script>

<dl
	class={[
		'grid gap-x-6 gap-y-2 text-sm',
		columns === 2 ? 'md:grid-cols-[auto_1fr_auto_1fr]' : 'grid-cols-[minmax(7rem,auto)_1fr]'
	]}
>
	{#each items as item (item.label)}
		<dt class="text-muted-foreground">{item.label}</dt>
		<dd class="min-w-0 break-words">
			{#if item.value == null || item.value === ''}
				<span class="text-muted-foreground">—</span>
			{:else if item.href}
				<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
				<a class="underline-offset-4 hover:underline" href={item.href}>{item.value}</a>
			{:else}
				{item.value}
			{/if}
		</dd>
	{/each}
</dl>
