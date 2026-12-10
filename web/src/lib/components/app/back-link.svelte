<script lang="ts">
	import ChevronLeftIcon from '@lucide/svelte/icons/chevron-left';
	import { Button } from '#lib/components/ui/button/index.js';

	/** «← Elenco» in cima alle pagine di dettaglio e di modifica. */
	let { href, label }: { href: string; label: string } = $props();
</script>

<Button
	variant="link"
	size="sm"
	class="h-auto w-fit p-0 text-muted-foreground hover:text-foreground"
	{href}
>
	<ChevronLeftIcon data-icon="inline-start" />
	{label}
</Button>
