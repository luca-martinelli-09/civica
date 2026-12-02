<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { defaultRights } from '#lib/components/person/guardian-rights.svelte';
	import { api, type Schemas } from '#lib/api.js';
	import PersonForm from '#lib/components/person/person-form.svelte';
	import { m } from '#lib/paraglide/messages.js';

	// dalla scheda di un minore o di un tutore: la nuova persona diventa subito l'altro della tutela
	const wardOf = page.url.searchParams.get('tutore_di');
	const guardianOf = page.url.searchParams.get('minore_di');

	async function create(input: Schemas['PersonInput']) {
		const person = await api<Schemas['Person']>('/persons', { method: 'POST', body: input });
		const [guardian_id, ward_id] = wardOf ? [person.id, wardOf] : [guardianOf, person.id];
		if (guardian_id && ward_id) {
			await api('/guardianships', {
				method: 'POST',
				body: { guardian_id, ward_id, ...defaultRights() } satisfies Schemas['NewGuardianship']
			});
		}
		await goto(resolve('/(app)/persone/[id]', { id: wardOf ?? guardianOf ?? person.id }));
	}
</script>

<svelte:head>
	<title>{m.person_new()} · {m.app_name()}</title>
</svelte:head>

<h1 class="text-[28px] leading-tight font-[650] tracking-[-0.02em]">{m.person_new()}</h1>
{#if wardOf || guardianOf}
	<p class="text-muted-foreground">
		{wardOf ? m.person_new_as_guardian() : m.person_new_as_ward()}
	</p>
{/if}
<PersonForm
	submitLabel={m.save()}
	cancelHref={wardOf || guardianOf
		? resolve('/(app)/persone/[id]', { id: (wardOf ?? guardianOf) as string })
		: resolve('/(app)/persone')}
	onsubmit={create}
/>
