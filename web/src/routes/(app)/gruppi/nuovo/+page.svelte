<script lang="ts">
	import { resolve } from '$app/paths';
	import { m } from '#lib/paraglide/messages.js';
	import GroupForm from '../group-form.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<svelte:head><title>{m.groups_new()} · {data.site.name}</title></svelte:head>

<GroupForm
	title={m.groups_new()}
	crumbs={[{ label: m.groups_title(), href: resolve('/(app)/gruppi') }]}
	units={data.units}
	lists={data.lists}
/>
