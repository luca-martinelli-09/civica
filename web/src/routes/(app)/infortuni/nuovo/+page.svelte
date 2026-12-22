<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import InjuryForm from '#lib/components/injuries/injury-form.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Un infortunio nuovo; salvato si apre la sua pagina, dove si aggiungono gli allegati. */
	let { data }: PageProps = $props();
	// svelte-ignore state_referenced_locally
	let person = $state<Schemas['PersonRow'] | null>(data.person);
	async function create(body: Schemas['InjuryInput']) {
		const { id } = await api<Schemas['Saved']>('/injuries', { method: 'POST', body });
		await goto(resolve('/(app)/infortuni/[id]', { id }), { replaceState: true });
	}
</script>

<svelte:head><title>{m.inj_new()} · {data.site.name}</title></svelte:head>

<InjuryForm
	title={m.inj_new()}
	offers={data.offers}
	policies={data.policies}
	bind:person
	cancelHref={resolve('/(app)/infortuni')}
	onsubmit={create}
/>
