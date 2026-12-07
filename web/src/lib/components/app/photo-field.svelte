<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { api } from '#lib/api.js';
	import PersonAvatar from '#lib/components/app/person-avatar.svelte';
	import SquareImageInput from '#lib/components/app/square-image-input.svelte';
	import { m } from '#lib/paraglide/messages.js';

	/** La foto grande di una persona o di un'organizzazione, con carica e togli se `path` c'è. */
	let {
		subject,
		path
	}: {
		subject: { first_name?: string; last_name?: string; name?: string; photo_url?: string | null };
		/** Indirizzo API della foto; senza, solo la foto. */
		path?: string;
	} = $props();

	const send = async (blob: Blob) => {
		await api(path!, { method: 'PUT', body: blob });
		await invalidateAll();
	};
	const remove = async () => {
		await api(path!, { method: 'DELETE' });
		await invalidateAll();
	};
</script>

<div class="flex flex-wrap items-center gap-3">
	<PersonAvatar person={subject} size={64} />
	{#if path}
		<SquareImageInput
			hasImage={!!subject.photo_url}
			label={m.photo_choose()}
			removeLabel={m.photo_remove()}
			onchange={send}
			onremove={remove}
		/>
	{/if}
</div>
