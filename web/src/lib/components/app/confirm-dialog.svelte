<script lang="ts" module>
	/**
	 * Un'azione da confermare: il titolo dice cosa, `detail` su cosa. Senza `action` toglie qualcosa
	 * (pulsante rosso, «Non si può annullare»); con `action`, il verbo del pulsante, è una modifica.
	 */
	export type Confirmation = {
		title: string;
		detail?: string;
		action?: string;
		/** Il toast a cosa fatta, di serie «Fatto»; vuoto se lo dà già `run`. */
		done?: string;
		run: () => Promise<unknown>;
	};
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
	description={last?.action
		? last.detail
		: [last?.detail, m.confirm_irreversible()].filter(Boolean).join(' · ')}
	submitLabel={last?.action ?? m.confirm_yes()}
	doneMessage={last?.done ?? m.done()}
	destructive={!last?.action}
	onsubmit={() => last!.run()}
/>
