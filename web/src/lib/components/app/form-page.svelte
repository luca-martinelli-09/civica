<script lang="ts">
	import type { Snippet } from 'svelte';
	import { goto } from '$app/navigation';
	import UnsavedGuard from '#lib/components/app/unsaved-guard.svelte';
	import { toast } from '#lib/toast.svelte.js';
	import { ApiError, UserError } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Modulo su una pagina sua (al posto delle finestre grandi): errori tradotti, attesa, e salvato
	 * torna a `doneHref`, se c'è (altrimenti ci pensa `onsubmit`).
	 */
	let {
		submitLabel = m.save(),
		doneMessage = m.saved(),
		cancelHref,
		doneHref,
		onsubmit,
		children
	}: {
		submitLabel?: string;
		/** Conferma mostrata a cosa fatta, con lo stesso verbo del pulsante. */
		doneMessage?: string;
		cancelHref: string;
		doneHref?: string;
		onsubmit: () => Promise<unknown>;
		children: Snippet;
	} = $props();

	let pending = $state(false);
	let error = $state<string | null>(null);
	// modifiche non salvate: uscendo dalla pagina si chiede prima
	let dirty = $state(false);
	async function submit(event: SubmitEvent) {
		event.preventDefault();
		pending = true;
		error = null;
		// onsubmit può già cambiare pagina: le modifiche si danno per salvate, e tornano in sospeso se fallisce
		const was = dirty;
		dirty = false;
		try {
			await onsubmit();
			toast(doneMessage);
			// eslint-disable-next-line svelte/no-navigation-without-resolve -- doneHref arriva da resolve()
			if (doneHref) await goto(doneHref, { invalidateAll: true });
		} catch (e) {
			dirty = was;
			error =
				e instanceof ApiError && e.detail
					? `${e.message} ${e.detail}`
					: e instanceof ApiError || e instanceof UserError
						? e.message
						: m.error_internal();
		} finally {
			pending = false;
		}
	}
</script>

<form onsubmit={submit} oninput={() => (dirty = true)} onchange={() => (dirty = true)}>
	<Card.Root>
		<Card.Content class="flex flex-col gap-4">
			{#if error}<ErrorAlert message={error} />{/if}
			{@render children()}
		</Card.Content>
		<Card.Footer class="justify-end gap-2 border-t">
			<Button variant="ghost" href={cancelHref}>{m.cancel()}</Button>
			<Button type="submit" disabled={pending}>
				{#if pending}<Spinner data-icon="inline-start" />{/if}
				{pending ? m.saving() : submitLabel}
			</Button>
		</Card.Footer>
	</Card.Root>
</form>

<UnsavedGuard bind:dirty />
