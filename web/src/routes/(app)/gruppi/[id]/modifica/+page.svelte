<script lang="ts">
	import { resolve } from '$app/paths';
	import { m } from '#lib/paraglide/messages.js';
	import GroupForm from '../../group-form.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<svelte:head><title>{m.groups_edit()} · {data.group.name} · {data.site.name}</title></svelte:head>

<GroupForm
	title={m.groups_edit()}
	crumbs={[
		{ label: m.groups_title(), href: resolve('/(app)/gruppi') },
		{ label: data.group.name, href: resolve('/(app)/gruppi/[id]', { id: data.group.id }) }
	]}
	current={m.edit()}
	group={data.group}
	units={data.units}
	lists={data.lists}
/>
