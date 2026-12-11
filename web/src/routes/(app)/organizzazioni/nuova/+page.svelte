<script lang="ts">
	import { resolve } from '$app/paths';
	import { m } from '#lib/paraglide/messages.js';
	import OrgForm from '../org-form.svelte';
</script>

<svelte:head><title>{m.orgs_new()} · {m.app_name()}</title></svelte:head>

<OrgForm
	title={m.orgs_new()}
	crumbs={[{ label: m.nav_parties(), href: `${resolve('/(app)/anagrafica')}?tipo=organizzazioni` }]}
/>
