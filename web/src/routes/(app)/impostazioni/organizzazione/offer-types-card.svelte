<script lang="ts">
	import { resolve } from '$app/paths';
	import PageSection from '#lib/components/app/page-section.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';

	// la modifica è sulla pagina tipi-offerta/[id], che carica da sé stati ereditati e regole fiscali
	let { types }: { types: Schemas['OfferType'][] } = $props();

	const deliveries: Record<string, () => string> = {
		group: m.delivery_group,
		individual: m.delivery_individual,
		shifts: m.delivery_shifts,
		membership: m.delivery_membership
	};
	const href = (id: string) =>
		resolve('/(app)/impostazioni/organizzazione/tipi-offerta/[id]', { id });

	type T = Schemas['OfferType'];
	const columns: Column<T>[] = [
		{ label: m.org_name(), cell: nameCell, primary: true },
		{ label: m.offer_types_delivery(), cell: deliveryCell },
		{ label: m.states_occurrence(), cell: occurrenceCell, from: 'lg', noMobile: true },
		{ label: m.states_attendance(), cell: attendanceCell, from: 'lg', noMobile: true }
	];
</script>

{#snippet nameCell(t: T)}<span class="font-medium">{t.name}</span>{/snippet}
{#snippet deliveryCell(t: T)}<Badge variant="secondary"
		>{deliveries[t.delivery]?.() ?? t.delivery}</Badge
	>{/snippet}
{#snippet occurrenceCell(t: T)}{t.occurrence.states.length}{/snippet}
{#snippet attendanceCell(t: T)}{t.attendance.states.length}{/snippet}
{#snippet menu(t: T)}
	<RowMenu
		name={t.name}
		actions={[{ label: m.edit(), href: href(t.id) }]}
		remove={{ run: () => api(`/offer-types/${t.id}`, { method: 'DELETE' }) }}
	/>
{/snippet}

<PageSection bare title={m.offer_types_title()}>
	{#snippet description()}{m.offer_types_description()}{/snippet}
	{#snippet action()}
		<Button size="sm" variant="outline" href={href('nuovo')}>
			<PlusIcon data-icon="inline-start" />
			{m.offer_types_new()}
		</Button>
	{/snippet}
	<DataTable
		rows={types}
		key={(t) => t.id}
		name={(t) => t.name}
		label={m.offer_types_title()}
		muted={(t) => !t.active}
		{columns}
		{menu}
		empty={{ title: m.offer_types_empty() }}
	/>
</PageSection>
