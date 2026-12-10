<script lang="ts">
	import { resolve } from '$app/paths';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import GroupForm from '../../group-form.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<svelte:head><title>{m.groups_edit()} · {data.group.name} · {m.app_name()}</title></svelte:head>

<PageHeader
	back={{ href: resolve('/(app)/gruppi/[id]', { id: data.group.id }), label: data.group.name }}
	title={m.groups_edit()}
/>
<GroupForm group={data.group} units={data.units} lists={data.lists} />
