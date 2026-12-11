<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import FormLayout from '#lib/components/app/form-layout.svelte';
	import PersonForm from '#lib/components/person/person-form.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const detail = $derived(resolve('/(app)/persone/[id]', { id: data.person.id }));

	async function update(input: Schemas['PersonInput'], values: Record<string, unknown>) {
		await api(`/persons/${data.person.id}`, { method: 'PUT', body: input });
		if (Object.keys(values).length > 0) {
			await api(`/persons/${data.person.id}/custom`, {
				method: 'PUT',
				body: { values }
			});
		}
		await goto(detail, { invalidateAll: true });
	}
</script>

<svelte:head>
	<title>{data.person.last_name} {data.person.first_name} · {m.app_name()}</title>
</svelte:head>

<FormLayout
	title={m.person_edit({ name: `${data.person.first_name} ${data.person.last_name}` })}
	crumbs={[
		{ label: m.nav_parties(), href: resolve('/(app)/anagrafica') },
		{ label: `${data.person.last_name} ${data.person.first_name}`, href: detail }
	]}
	current={m.edit()}
>
	<PersonForm
		initial={data.person}
		custom={data.custom.values as Record<string, unknown>}
		hidden={data.custom.hidden}
		submitLabel={m.save()}
		cancelHref={detail}
		onsubmit={update}
	/>
</FormLayout>
