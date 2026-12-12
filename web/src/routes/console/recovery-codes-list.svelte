<script lang="ts">
	import { Button } from '#lib/components/ui/button/index.js';
	import { toast } from '#lib/toast.svelte.js';
	import { m } from '#lib/paraglide/messages.js';

	/** I codici di recupero mostrati una volta sola, da copiare o scaricare. */
	let { codes }: { codes: string[] } = $props();

	async function copy() {
		await navigator.clipboard.writeText(codes.join('\n'));
		toast(m.twofa_recovery_copied());
	}
	function download() {
		const blob = new Blob([codes.join('\n') + '\n'], { type: 'text/plain' });
		const link = document.createElement('a');
		link.href = URL.createObjectURL(blob);
		link.download = 'codici-di-recupero-console.txt';
		link.click();
		URL.revokeObjectURL(link.href);
	}
</script>

<div class="flex flex-col gap-3">
	<ul class="grid grid-cols-2 gap-2 rounded-md border p-3 font-mono text-sm">
		{#each codes as c (c)}<li>{c}</li>{/each}
	</ul>
	<div class="flex flex-wrap gap-2">
		<Button variant="outline" size="sm" onclick={copy}>{m.twofa_recovery_copy()}</Button>
		<Button variant="outline" size="sm" onclick={download}>{m.twofa_recovery_download()}</Button>
	</div>
</div>
