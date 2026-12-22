<script lang="ts">
	import { resolve } from '$app/paths';
	import { m } from '#lib/paraglide/messages.js';
	import EngagementForm from '../../engagement-form.svelte';
	import type { PageProps } from './$types';

	/** Modifica di un incarico, con il modulo della creazione. */
	let { data }: PageProps = $props();
</script>

<svelte:head
	><title>{m.staff_edit()} · {data.engagement.person_name} · {data.site.name}</title></svelte:head
>

<EngagementForm
	title={m.staff_edit()}
	description={`${data.engagement.person_name} · ${data.engagement.role_label}`}
	crumbs={[{ label: m.staff_title(), href: resolve('/(app)/staff') }]}
	current={data.engagement.person_name}
	engagement={data.engagement}
	person={data.person}
	structure={data.structure}
	roles={data.roles}
/>
