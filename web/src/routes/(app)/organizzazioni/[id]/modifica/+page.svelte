<script lang="ts">
	import { resolve } from '$app/paths';
	import { m } from '#lib/paraglide/messages.js';
	import OrgForm from '../../org-form.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const o = $derived(data.organization);
</script>

<svelte:head><title>{m.org_edit({ name: o.name })} · {data.site.name}</title></svelte:head>

<OrgForm
	title={m.org_edit({ name: o.name })}
	crumbs={[
		{ label: m.nav_parties(), href: `${resolve('/(app)/anagrafica')}?tipo=organizzazioni` },
		{ label: o.name, href: resolve('/(app)/organizzazioni/[id]', { id: o.id ?? '' }) }
	]}
	current={m.edit()}
	organization={o}
/>
