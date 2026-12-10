<script lang="ts">
	import { resolve } from '$app/paths';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import AssetForm from '../../asset-form.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<svelte:head><title>{m.inventory_edit()} · {data.asset.name} · {m.app_name()}</title></svelte:head>

<PageHeader
	back={{ href: resolve('/(app)/inventario/[id]', { id: data.asset.id }), label: data.asset.name }}
	title={m.inventory_edit()}
/>
<AssetForm
	asset={data.asset}
	categories={data.categories}
	options={data.options}
	structure={data.structure}
	lists={data.lists}
	fieldGroups={data.fieldGroups}
/>
