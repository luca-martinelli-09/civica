<script lang="ts">
	import LockIcon from '@lucide/svelte/icons/lock';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import type { Schemas } from '#lib/api.js';
	import CustomFieldInputs from '#lib/components/app/custom-field-inputs.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { changedValues } from '#lib/components/party/custom-field-sections.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { customValue } from '#lib/custom-fields.js';
	import { m } from '#lib/paraglide/messages.js';

	type Values = Record<string, unknown>;
	/**
	 * Un gruppo di campi personalizzati nella Panoramica di una persona o di un'organizzazione; senza
	 * valori, lo stato vuoto compatto. Chi lo usa salta i gruppi con soli campi che l'account non legge.
	 */
	let {
		group,
		values,
		hidden = [],
		lists,
		save
	}: {
		group: Schemas['FieldGroup'];
		values: Values;
		/** I campi che l'account non legge. */
		hidden?: string[];
		lists: Schemas['OptionList'][];
		/** Salva solo i campi cambiati (`null` toglie il valore). */
		save: (changed: Values) => Promise<unknown>;
	} = $props();

	const fields = $derived(group.fields.filter((f) => f.active));
	const filled = (v: unknown) => v != null && v !== '' && !(Array.isArray(v) && v.length === 0);
	// solo i campi nascosti senza valore: niente da mostrare, nemmeno il lucchetto
	const empty = $derived(fields.every((f) => !hidden.includes(f.key) && !filled(values[f.key])));
	let open = $state(false);
	let form = $state<Values>({});

	const show = (f: Schemas['FieldDef']) => customValue(f, values[f.key], lists);

	function edit() {
		form = Object.fromEntries(
			fields
				.filter((f) => !hidden.includes(f.key))
				.map((f) => [f.key, values[f.key] ?? (f.type === 'multi_choice' ? [] : null)])
		);
		open = true;
	}
</script>

<PageSection title={group.name}>
	{#snippet action()}
		{#if fields.some((f) => !hidden.includes(f.key))}
			<Button size="sm" variant="outline" onclick={edit}>
				<PencilIcon data-icon="inline-start" />
				{m.edit()}
			</Button>
		{/if}
	{/snippet}
	{#if empty}
		<EmptyState title={m.custom_none()} />
	{:else}
		<dl class="grid grid-cols-[minmax(7rem,auto)_1fr] gap-x-6 gap-y-2 text-sm">
			{#each fields as f (f.id)}
				<dt class="text-muted-foreground">{f.label}</dt>
				<dd class="whitespace-pre-line">
					{#if hidden.includes(f.key)}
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
	{/if}
</PageSection>

<FormDialog bind:open title={group.name} onsubmit={() => save(changedValues(form, values))}>
	<CustomFieldInputs fields={fields.filter((f) => !hidden.includes(f.key))} {lists} bind:form />
</FormDialog>
