<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import FieldsCard from './fields-card.svelte';
	import OptionListsCard from './option-lists-card.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<svelte:head>
	<title>{m.nav_fields()} · {m.app_name()}</title>
</svelte:head>

<header class="flex flex-col gap-1">
	<h1 class="text-2xl leading-tight font-semibold tracking-tight">{m.nav_fields()}</h1>
	<p class="max-w-3xl text-sm text-muted-foreground">{m.fields_page_description()}</p>
</header>

<div class="flex max-w-4xl flex-col gap-4">
	<FieldsCard groups={data.groups} lists={data.lists} roles={data.roles} />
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
