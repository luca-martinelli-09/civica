<script lang="ts">
	import type { Snippet } from 'svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import type { Crumb } from '#lib/components/app/crumbs.svelte';

	/**
	 * La pagina di un modulo: percorso e titolo in testa allineati come in ogni altra pagina, il
	 * modulo centrato e largo al massimo 920px. La usa
	 * `FormPage`; i moduli con la loro logica (es. la persona) la usano direttamente.
	 */
	let {
		title,
		description,
		crumbs,
		current,
		header,
		children
	}: {
		title: string;
		description?: string;
		crumbs?: Crumb[];
		current?: string;
		header?: Snippet;
		children: Snippet;
	} = $props();
</script>

<!-- la testata fuori dal contenitore stretto, perché la sua fascia sticky prenda tutta la larghezza -->
<PageHeader {title} {description} {crumbs} {current}>
	{#if header}{@render header()}{/if}
</PageHeader>
<!-- `data-bleed`: ha già la sua larghezza, il portale non la limita -->
<div data-bleed class="mx-auto flex w-full max-w-230 flex-col gap-6">
	{@render children()}
</div>
