<script lang="ts">
	import PageSection from '#lib/components/app/page-section.svelte';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { resolve } from '$app/paths';
	import * as Field from '#lib/components/ui/field/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Add-on: altre offerte che si prendono solo insieme a un'iscrizione a questa. */
	let {
		offer,
		addons,
		offers
	}: { offer: string; addons: Schemas['Addon'][]; offers: Schemas['Offer'][] } = $props();

	let open = $state(false);
	let picked = $state<string[]>([]);
	const others = $derived(offers.filter((o) => o.id !== offer));

	const save = () =>
		api(`/offers/${offer}/addons`, {
			method: 'PUT',
			body: { addon_offer_ids: picked } satisfies Schemas['AddonsInput']
		});
	const remove = (id: string) =>
		api(`/offers/${offer}/addons`, {
			method: 'PUT',
			body: {
				addon_offer_ids: addons.map((a) => a.offer_id).filter((x) => x !== id)
			} satisfies Schemas['AddonsInput']
		});
	const columns: Column<Schemas['Addon']>[] = [
		{ label: m.addons_col_offer(), cell: nameCell, primary: true }
	];
</script>

{#snippet nameCell(a: Schemas['Addon'])}
	<a
		class="font-medium underline-offset-4 hover:underline"
		href={resolve('/(app)/offerte/[id]', { id: a.offer_id })}>{a.name}</a
	>
{/snippet}
{#snippet menu(a: Schemas['Addon'])}
	<RowMenu
		name={a.name}
		actions={[{ label: m.ledger_open(), href: resolve('/(app)/offerte/[id]', { id: a.offer_id }) }]}
		remove={{
			run: () => remove(a.offer_id),
			label: m.addons_remove(),
			hint: m.addons_remove_hint()
		}}
	/>
{/snippet}

<PageSection bare title={m.addons_title()}>
	{#snippet description()}{m.addons_description()}{/snippet}
	{#snippet action()}
		<Button
			size="sm"
			variant="outline"
			disabled={others.length === 0}
			onclick={() => ((picked = addons.map((a) => a.offer_id)), (open = true))}
		>
			<PencilIcon data-icon="inline-start" />
			{m.addons_edit()}
		</Button>
	{/snippet}
	<DataTable
		rows={addons}
		key={(a) => a.offer_id}
		name={(a) => a.name}
		label={m.addons_title()}
		{columns}
		{menu}
		empty={{ title: m.addons_empty() }}
	/>
</PageSection>

<FormDialog bind:open title={m.addons_title()} onsubmit={save}>
	<Field.FieldSet>
		<Field.FieldLegend variant="label">{m.addons_pick()}</Field.FieldLegend>
		<div data-slot="checkbox-group" class="flex flex-col gap-3">
			{#each others as o (o.id)}
				<Field.Field orientation="horizontal">
					<Checkbox
						id="addon-{o.id}"
						checked={picked.includes(o.id)}
						onCheckedChange={(v) =>
							(picked = v ? [...picked, o.id] : picked.filter((x) => x !== o.id))}
					/>
					<Field.FieldLabel for="addon-{o.id}" class="font-normal">{o.name}</Field.FieldLabel>
				</Field.Field>
			{/each}
		</div>
	</Field.FieldSet>
</FormDialog>
