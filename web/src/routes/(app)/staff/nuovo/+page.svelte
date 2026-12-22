<script lang="ts">
	import { resolve } from '$app/paths';
	import { m } from '#lib/paraglide/messages.js';
	import EngagementForm from '../engagement-form.svelte';
	import type { PageProps } from './$types';

	/** Nuovo incarico, su una pagina sua. */
	let { data }: PageProps = $props();
</script>

<svelte:head><title>{m.staff_new()} · {data.site.name}</title></svelte:head>

<EngagementForm
	title={m.staff_new()}
	crumbs={[{ label: m.staff_title(), href: resolve('/(app)/staff') }]}
	structure={data.structure}
	roles={data.roles}
/>
