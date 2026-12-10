<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import FieldsCard from './fields-card.svelte';
	import OptionListsCard from './option-lists-card.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<svelte:head>
	<title>{m.nav_fields()} · {m.app_name()}</title>
</svelte:head>

<PageHeader title={m.nav_fields()} description={m.fields_page_description()} />

<div class="flex flex-col gap-4">
	<FieldsCard groups={data.groups} lists={data.lists} roles={data.roles} />
	<FieldsCard
		entity="organization"
		groups={data.organizationGroups}
		lists={data.lists}
		roles={data.roles}
	/>
	<FieldsCard
		entity="relationship"
		groups={data.relationshipGroups}
		lists={data.lists}
		roles={data.roles}
	/>
	<FieldsCard
		entity="asset"
		groups={data.assetGroups}
		categories={data.categories.filter((c) => c.mode === 'item')}
		lists={data.lists}
		roles={data.roles}
	/>
	<OptionListsCard lists={data.lists} />
</div>
