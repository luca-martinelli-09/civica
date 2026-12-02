<script lang="ts">
	import LockIcon from '@lucide/svelte/icons/lock';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import { api, type Schemas } from '#lib/api.js';
	import CustomFieldInputs from '#lib/components/app/custom-field-inputs.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	type Values = Record<string, unknown>;
	let {
		personId,
		group,
		custom,
		lists
	}: {
		personId: string;
		group: Schemas['FieldGroup'];
		custom: Schemas['CustomValues'];
		lists: Schemas['OptionList'][];
	} = $props();

	const values = $derived(custom.values as Values);
	const fields = $derived(group.fields.filter((f) => f.active));
	let open = $state(false);
	let form = $state<Values>({});

	const items = (f: Schemas['FieldDef']) =>
		lists.find((l) => l.id === f.option_list_id)?.items.filter((i) => i.active !== false) ?? [];
	const itemLabel = (f: Schemas['FieldDef'], code: unknown) =>
		items(f).find((i) => i.code === code)?.label ?? String(code);

	function show(f: Schemas['FieldDef']): string {
		const v = values[f.key];
		if (v == null || v === '') return '—';
		switch (f.type) {
			case 'boolean':
				return v ? m.yes() : m.no();
			case 'date':
				return new Date(String(v)).toLocaleDateString(getLocale());
			case 'choice':
				return itemLabel(f, v);
			case 'multi_choice':
				return (v as unknown[]).map((c) => itemLabel(f, c)).join(', ') || '—';
			default:
				return String(v);
		}
	}

	function edit() {
		form = Object.fromEntries(
			fields
				.filter((f) => !custom.hidden.includes(f.key))
				.map((f) => [f.key, values[f.key] ?? (f.type === 'multi_choice' ? [] : null)])
		);
		open = true;
	}

	/** Solo i campi cambiati; i testi vuoti tolgono il valore. */
	function save() {
		const changed = Object.fromEntries(
			Object.entries(form)
				.map(([k, v]) => [k, v === '' ? null : v])
				.filter(([k, v]) => JSON.stringify(v) !== JSON.stringify(values[k as string] ?? null))
		);
		return api(`/persons/${personId}/custom`, {
			method: 'PUT',
			body: { values: changed } satisfies Schemas['CustomUpdate']
		});
	}
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{group.name}</h2></Card.Title>
	</Card.Header>
	<Card.Content>
		<dl class="grid grid-cols-[auto_1fr] gap-x-4 gap-y-2 text-sm">
			{#each fields as f (f.id)}
				<dt class="text-muted-foreground">{f.label}</dt>
				<dd class="whitespace-pre-line">
					{#if custom.hidden.includes(f.key)}
						<span class="inline-flex items-center gap-1 text-muted-foreground">
							<LockIcon class="size-3" />
							{m.field_hidden()}
						</span>
					{:else}
						{show(f)}
					{/if}
				</dd>
			{/each}
		</dl>
	</Card.Content>
	{#if fields.some((f) => !custom.hidden.includes(f.key))}
		<Card.Footer>
			<Button variant="outline" onclick={edit}>
				<PencilIcon data-icon="inline-start" />
				{m.edit()}
			</Button>
		</Card.Footer>
	{/if}
</Card.Root>

<FormDialog bind:open title={group.name} onsubmit={save}>
	<CustomFieldInputs
		fields={fields.filter((f) => !custom.hidden.includes(f.key))}
		{lists}
		bind:form
	/>
</FormDialog>
