<script lang="ts">
	import { resolve } from '$app/paths';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import OrgForm from '../org-form.svelte';
</script>

<svelte:head><title>{m.orgs_new()} · {m.app_name()}</title></svelte:head>

<PageHeader
	back={{ href: `${resolve('/(app)/anagrafica')}?tipo=organizzazioni`, label: m.nav_parties() }}
	title={m.orgs_new()}
/>
<OrgForm />
