<script lang="ts">
	import PlusIcon from '@lucide/svelte/icons/plus';
	import XIcon from '@lucide/svelte/icons/x';
	import { api, type Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';

	let { lists }: { lists: Schemas['OptionList'][] } = $props();

	let open = $state(false);
	let editing = $state<string | null>(null);
	let form = $state<Schemas['OptionListInput']>({ code: '', name: '', items: [] });

	/** Codice delle voci: dall'etichetta, con trattini bassi (vale anche nelle condizioni). */
	const itemCode = (label: string) => slug(label).replaceAll('-', '_');

	function edit(list?: Schemas['OptionList']) {
		editing = list?.id ?? null;
		form = list
			? { code: list.code, name: list.name, items: list.items.filter((i) => i.active !== false) }
			: { code: '', name: '', items: [{ code: '', label: '', active: true }] };
		open = true;
	}

	function save() {
		const body = {
			...form,
			items: form.items
				.filter((i) => i.label.trim())
				.map((i) => ({ ...i, code: i.code || itemCode(i.label) }))
		};
		return editing
			? api(`/option-lists/${editing}`, { method: 'PUT', body })
			: api('/option-lists', {
					method: 'POST',
					body: { ...body, code: body.code || slug(body.name) }
				});
	}

	type L = Schemas['OptionList'];
	const columns: Column<L>[] = [
		{ label: m.org_name(), cell: nameCell, primary: true },
		{ label: m.fields_col_items(), cell: itemsCell }
	];
</script>

{#snippet nameCell(list: L)}<span class="font-medium">{list.name}</span>{/snippet}
{#snippet itemsCell(list: L)}
	<span class="flex flex-wrap gap-1">
		{#each list.items.filter((i) => i.active !== false) as item (item.code)}
			<Badge variant="outline">{item.label}</Badge>
		{/each}
	</span>
{/snippet}
{#snippet menu(list: L)}
	<RowMenu name={list.name} actions={[{ label: m.edit(), onselect: () => edit(list) }]} />
{/snippet}

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.fields_lists()}</h2></Card.Title>
		<Card.Description>{m.fields_lists_description()}</Card.Description>
		<Card.Action>
			<Button size="sm" variant="outline" onclick={() => edit()}>
				<PlusIcon data-icon="inline-start" />
				{m.fields_list_new()}
			</Button>
		</Card.Action>
	</Card.Header>
	<Card.Content>
		{#if lists.length === 0}
			<p class="text-sm text-muted-foreground">{m.fields_lists_empty()}</p>
		{:else}
			<DataTable
				rows={lists}
				key={(l) => l.id}
				name={(l) => l.name}
				label={m.fields_lists()}
				{columns}
				{menu}
			/>
		{/if}
	</Card.Content>
</Card.Root>

<FormDialog bind:open title={editing ? form.name : m.fields_list_new()} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="list-name">{m.org_name()}</Field.FieldLabel>
			<Input id="list-name" required bind:value={form.name} />
		</Field.Field>
		<Field.FieldSet>
			<Field.FieldLegend variant="label">{m.fields_list_items()}</Field.FieldLegend>
			<div class="flex flex-col gap-2">
				{#each form.items as item, i (i)}
					<div class="flex gap-2">
						<Input aria-label={m.fields_list_item({ n: i + 1 })} bind:value={item.label} />
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.fields_list_item_remove()}
							onclick={() => form.items.splice(i, 1)}
						>
							<XIcon />
						</Button>
					</div>
				{/each}
				<Button
					variant="link"
					class="self-start px-0"
					onclick={() => form.items.push({ code: '', label: '', active: true })}
				>
					<PlusIcon data-icon="inline-start" />
					{m.fields_list_item_add()}
				</Button>
			</div>
			<Field.FieldDescription>{m.fields_list_items_hint()}</Field.FieldDescription>
		</Field.FieldSet>
	</Field.FieldGroup>
</FormDialog>
