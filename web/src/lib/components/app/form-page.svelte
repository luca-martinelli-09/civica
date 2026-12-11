<script lang="ts">
	import { changesForm, clearFieldErrors, formError } from '#lib/field-errors.js';
	import type { Snippet } from 'svelte';
	import { goto } from '$app/navigation';
	import UnsavedGuard from '#lib/components/app/unsaved-guard.svelte';
	import { toast } from '#lib/toast.svelte.js';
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
		sections = false,
		children
	}: {
		submitLabel?: string;
		/** Conferma mostrata a cosa fatta, con lo stesso verbo del pulsante. */
		doneMessage?: string;
		cancelHref: string;
		doneHref?: string;
		onsubmit: () => Promise<unknown>;
		/** Modulo lungo diviso in `PageSection`, senza riquadro, con i pulsanti fissi in fondo. */
		sections?: boolean;
		children: Snippet;
	} = $props();

	let pending = $state(false);
	let error = $state<string | null>(null);
	// modifiche non salvate: uscendo dalla pagina si chiede prima
	let dirty = $state(false);
	async function submit(event: SubmitEvent) {
		event.preventDefault();
		const form = event.currentTarget as HTMLFormElement;
		clearFieldErrors(form);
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
			error = formError(e, form);
		} finally {
			pending = false;
		}
	}
</script>

<!-- i clic dei pulsanti interni, anche da tastiera, segnano le modifiche -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<form
	onsubmit={submit}
	oninput={() => (dirty = true)}
	onchange={() => (dirty = true)}
	onclick={(e) => changesForm(e) && (dirty = true)}
>
	{#if sections}
		<div class="flex flex-col gap-6">
			{#if error}<ErrorAlert message={error} />{/if}
			{@render children()}
		</div>
		<div
			class="sticky bottom-0 z-10 -mx-4 mt-6 -mb-4 flex justify-end gap-2 border-t bg-background/95 px-4 py-3 backdrop-blur supports-[backdrop-filter]:bg-background/80 sm:-mx-6 sm:-mb-6 sm:px-6"
		>
			{@render actions()}
		</div>
	{:else}
		<Card.Root>
			<Card.Content class="flex flex-col gap-4">
				{#if error}<ErrorAlert message={error} />{/if}
				{@render children()}
			</Card.Content>
			<Card.Footer class="justify-end gap-2 border-t">
				{@render actions()}
			</Card.Footer>
		</Card.Root>
	{/if}
</form>

{#snippet actions()}
	<Button variant="ghost" href={cancelHref}>{m.cancel()}</Button>
	<Button type="submit" disabled={pending}>
		{#if pending}<Spinner data-icon="inline-start" />{/if}
		{pending ? m.saving() : submitLabel}
	</Button>
{/snippet}

<UnsavedGuard bind:dirty />
