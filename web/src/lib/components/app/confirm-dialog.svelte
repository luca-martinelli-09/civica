<script lang="ts" module>
	/** Un'azione che toglie qualcosa, da confermare: il titolo dice cosa, `detail` su cosa. */
	export type Confirmation = { title: string; detail?: string; run: () => Promise<unknown> };
</script>

<script lang="ts">
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { m } from '#lib/paraglide/messages.js';

	let { confirmation = $bindable() }: { confirmation: Confirmation | null } = $props();

	// l'ultima chiesta resta mostrata mentre la finestra si chiude
	let last = $state<Confirmation | null>(null);
	$effect(() => {
		if (confirmation) last = confirmation;
	});
</script>

<FormDialog
	bind:open={() => confirmation !== null, (o) => !o && (confirmation = null)}
	title={last?.title ?? ''}
	description={[last?.detail, m.confirm_irreversible()].filter(Boolean).join(' · ')}
	submitLabel={m.confirm_yes()}
	destructive
	onsubmit={() => last!.run()}
/>
