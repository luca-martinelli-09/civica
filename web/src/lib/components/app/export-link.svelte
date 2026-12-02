<script lang="ts">
	import { resolve } from '$app/paths';
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** «Esporta…»: apre Esportazioni già sull'elenco della pagina e con i suoi filtri. */
	let {
		list,
		params = {},
		label = m.exp_link()
	}: {
		/** Codice dell'elenco del catalogo (`people`, `movements`…). */
		list: string;
		params?: Record<string, string | number | null | undefined>;
		label?: string;
	} = $props();

	const href = $derived(
		`${resolve('/(app)/esportazioni')}?${new URLSearchParams(
			Object.entries({ elenco: list, ...params })
				.filter(([, v]) => v != null && v !== '')
				.map(([k, v]) => [k, String(v)])
		)}`
	);
</script>

<Button size="sm" variant="outline" {href}>
	<FileDownIcon data-icon="inline-start" />
	{label}
</Button>
