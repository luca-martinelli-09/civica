<script lang="ts">
	import { resolve } from '$app/paths';
	import { m } from '#lib/paraglide/messages.js';
	import OrgForm from '../org-form.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<svelte:head><title>{m.orgs_new()} · {data.site.name}</title></svelte:head>

<OrgForm
	title={m.orgs_new()}
	crumbs={[{ label: m.nav_parties(), href: `${resolve('/(app)/anagrafica')}?tipo=organizzazioni` }]}
/>
