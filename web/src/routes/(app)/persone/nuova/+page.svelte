<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { defaultRights } from '#lib/components/person/guardian-rights.svelte';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import { toast } from '#lib/toast.svelte.js';
	import FormLayout from '#lib/components/app/form-layout.svelte';
	import PersonForm from '#lib/components/person/person-form.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	// dalla scheda di un minore o di un tutore: la nuova persona diventa subito l'altro della tutela
	const wardOf = page.url.searchParams.get('tutore_di');
	const guardianOf = page.url.searchParams.get('minore_di');

	async function create(input: Schemas['PersonInput'], values: Record<string, unknown>) {
		const person = await api<Schemas['Person']>('/persons', { method: 'POST', body: input });
		if (Object.keys(values).length > 0) {
			// la persona c'è già: se i campi personalizzati non si salvano si va alla sua scheda per
			// ricompilarli, invece di restare qui e crearla due volte
			try {
				await api(`/persons/${person.id}/custom`, {
					method: 'PUT',
					body: { values }
				});
			} catch (e) {
				toast(e instanceof ApiError ? e.message : m.error_internal());
				// eslint-disable-next-line svelte/no-navigation-without-resolve -- parte da resolve()
				return goto(`${resolve('/(app)/persone/[id]', { id: person.id })}?sezione=campi`, {
					replaceState: true
				});
			}
		}
		const [guardian_id, ward_id] = wardOf ? [person.id, wardOf] : [guardianOf, person.id];
		if (guardian_id && ward_id) {
			await api('/guardianships', {
				method: 'POST',
				body: { guardian_id, ward_id, ...defaultRights() } satisfies Schemas['NewGuardianship']
			});
		}
		// la scheda prende il posto del modulo: Indietro non torna al modulo vuoto
		await goto(resolve('/(app)/persone/[id]', { id: wardOf ?? guardianOf ?? person.id }), {
			replaceState: true
		});
	}
</script>

<svelte:head>
	<title>{m.person_new()} · {data.site.name}</title>
</svelte:head>

<FormLayout
	title={m.person_new()}
	description={wardOf || guardianOf
		? wardOf
			? m.person_new_as_guardian()
			: m.person_new_as_ward()
		: undefined}
	crumbs={[{ label: m.nav_parties(), href: resolve('/(app)/anagrafica') }]}
>
	<PersonForm
		submitLabel={m.save()}
		cancelHref={wardOf || guardianOf
			? resolve('/(app)/persone/[id]', { id: (wardOf ?? guardianOf) as string })
			: `${resolve('/(app)/anagrafica')}?tipo=persone`}
		onsubmit={create}
	/>
</FormLayout>
