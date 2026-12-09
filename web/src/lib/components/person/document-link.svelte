<script lang="ts">
	import ExternalLinkIcon from '@lucide/svelte/icons/external-link';
	import { Button } from '#lib/components/ui/button/index.js';

	/** Il link di un documento (es. una cartella Drive): si apre in una nuova scheda. */
	let { url }: { url: string } = $props();

	// Un indirizzo che non si legge si mostra com'è, senza rompere la riga.
	const host = $derived.by(() => {
		try {
			return new URL(url).host;
		} catch {
			return url;
		}
	});
</script>

<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- link esterno, non una pagina -->
<Button variant="ghost" size="sm" href={url} title={url} target="_blank" rel="noopener noreferrer">
	<ExternalLinkIcon data-icon="inline-start" />
	<span class="max-w-40 truncate">{host}</span>
</Button>
