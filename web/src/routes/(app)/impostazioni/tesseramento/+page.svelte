<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import type { FilterField } from '#lib/filters.js';
	import Building2Icon from '@lucide/svelte/icons/building-2';
	import { m } from '#lib/paraglide/messages.js';
	import RulesCard from './rules-card.svelte';
	import TypesCard from './types-card.svelte';
	import WalletCard from './wallet-card.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const entityField: FilterField = $derived({
		key: 'entita',
		label: m.ms_entity(),
		icon: Building2Icon,
		kind: 'select',
		fixed: true,
		options: data.entities.map((e) => ({ value: e.id, label: e.name })),
		default: [data.entity]
	});
</script>

<svelte:head><title>{m.ms_title()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.ms_title()} description={m.ms_description()} />

<div class="flex flex-col gap-4">
	{#if data.entities.length > 1}<FilterBar fields={[entityField]} search={false} />{/if}
	<TypesCard entity={data.entity} types={data.types} />
	<RulesCard entity={data.entity} types={data.types} rules={data.rules} />
	{#if data.wallet}
		<WalletCard entity={data.entity} pass={data.wallet} branding={data.branding} />
	{/if}
</div>
