<script lang="ts">
	import { resolve } from '$app/paths';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import OrgForm from '../../org-form.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const o = $derived(data.organization);
</script>

<svelte:head><title>{m.org_edit({ name: o.name })} · {m.app_name()}</title></svelte:head>

<PageHeader
	back={{ href: resolve('/(app)/organizzazioni/[id]', { id: o.id ?? '' }), label: o.name }}
	title={m.org_edit({ name: o.name })}
/>
<OrgForm organization={o} />
