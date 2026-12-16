<script lang="ts">
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { m } from '#lib/paraglide/messages.js';

	let { entity, types }: { entity: string; types: Schemas['MembershipType'][] } = $props();

	const admissions: Record<string, () => string> = {
		board_resolution: m.admission_board_resolution,
		on_payment_with_ratification: m.admission_on_payment_with_ratification,
		delegated: m.admission_delegated
	};

	const edit = (id: string) => resolve('/(app)/impostazioni/tesseramento/tipi/[id]', { id });

	type T = Schemas['MembershipType'];
	const columns: Column<T>[] = [
		{ label: m.org_name(), cell: nameCell, primary: true },
		{ label: m.ms_col_period(), cell: periodCell },
		{ label: m.ms_col_admission(), cell: admissionCell, from: 'lg' }
	];
</script>

{#snippet nameCell(t: T)}<span class="font-medium">{t.name}</span>{/snippet}
{#snippet periodCell(t: T)}
	{m.ms_type_summary({
		period: t.period_kind === 'fixed' ? m.ms_period_fixed() : m.ms_period_rolling(),
		months: t.duration_months
	})}
{/snippet}
{#snippet admissionCell(t: T)}{admissions[t.admission_mode]?.() ?? t.admission_mode}{/snippet}
{#snippet menu(t: T)}
	<RowMenu
		name={t.name}
		actions={[{ label: m.edit(), href: edit(t.id) }]}
		remove={{ run: () => api(`/membership-types/${t.id}`, { method: 'DELETE' }) }}
	/>
{/snippet}

<PageSection bare title={m.ms_types()}>
	{#snippet action()}
		<Button
			size="sm"
			variant="outline"
			href={entity ? `${edit('nuovo')}?entita=${entity}` : undefined}
			disabled={!entity}
		>
			<PlusIcon data-icon="inline-start" />
			{m.ms_type_new()}
		</Button>
	{/snippet}
	<DataTable
		rows={types}
		key={(t) => t.id}
		name={(t) => t.name}
		label={m.ms_types()}
		{columns}
		{menu}
		muted={(t) => !t.active}
		empty={{ title: m.ms_types_empty() }}
	/>
</PageSection>
