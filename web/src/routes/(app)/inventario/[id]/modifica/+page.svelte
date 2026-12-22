<script lang="ts">
	import { resolve } from '$app/paths';
	import { m } from '#lib/paraglide/messages.js';
	import AssetForm from '../../asset-form.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<svelte:head><title>{m.inventory_edit()} · {data.asset.name} · {data.site.name}</title></svelte:head
>

<AssetForm
	title={m.inventory_edit()}
	crumbs={[
		{ label: m.nav_inventory(), href: resolve('/(app)/inventario') },
		{ label: data.asset.name, href: resolve('/(app)/inventario/[id]', { id: data.asset.id }) }
	]}
	current={m.edit()}
	asset={data.asset}
	categories={data.categories}
	options={data.options}
	structure={data.structure}
	lists={data.lists}
	fieldGroups={data.fieldGroups}
/>
