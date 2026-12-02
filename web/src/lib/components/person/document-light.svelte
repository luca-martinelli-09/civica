<script lang="ts">
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Semaforo dei documenti a scadenza: niente se è tutto a posto. */
	let { light }: { light: string | null | undefined } = $props();
</script>

{#if light === 'expired'}
	<Badge variant="destructive">{m.doc_expired()}</Badge>
{:else if light === 'expiring'}
	<Badge variant="outline" class="border-amber-500 text-amber-700 dark:text-amber-400">
		{m.doc_expiring()}
	</Badge>
{/if}
