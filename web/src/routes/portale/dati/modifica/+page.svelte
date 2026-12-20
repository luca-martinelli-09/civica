<script lang="ts">
	import { resolve } from '$app/paths';
	import FormPage from '#lib/components/app/form-page.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import ProfileFields, { profileForm, saveProfileForm } from '../profile-fields.svelte';
	import type { PageProps } from './$types';

	/**
	 * Modifica dei dati di una persona della famiglia in un'unica pagina, come la scheda della
	 * persona nel back-office: sezioni in card, paesi con la bandierina, Annulla e Salva in fondo.
	 */
	let { data }: PageProps = $props();
	const p = $derived(data.profile);
	const name = $derived(`${p.person.first_name} ${p.person.last_name}`);
	const back = $derived(`${resolve('/portale/dati')}?persona=${p.person.id}`);

	// svelte-ignore state_referenced_locally
	let form = $state(profileForm(p));
	// svelte-ignore state_referenced_locally
	let custom = $state<Record<string, unknown>>({ ...data.custom.values });
</script>

<svelte:head><title>{m.portal_data_edit()} · {data.site.name}</title></svelte:head>

<FormPage
	title={m.person_edit({ name })}
	current={m.portal_data_edit()}
	crumbs={[
		{ label: m.portal_nav_profile(), href: resolve('/portale/profilo') },
		{ label: m.portal_data_title(), href: back }
	]}
	value={{ form, custom }}
	onsubmit={() => saveProfileForm(p, data.custom, form, custom)}
>
	<ProfileFields profile={p} customData={data.custom} bind:form bind:custom />
</FormPage>
