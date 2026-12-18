<script lang="ts" module>
	import type { CustomField } from '#lib/custom-fields.js';

	/** Una cosa da cambiare in massa: la categoria (con le sue scelte) o un campo aggiuntivo. */
	export type BulkTarget =
		| { kind: 'category'; label: string; choices: { value: string; label: string }[] }
		| { kind: 'custom'; label: string; field: CustomField };
</script>

<script lang="ts">
	import { api, UserError, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import CustomFieldInputs from '#lib/components/app/custom-field-inputs.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { customValue, type CustomList } from '#lib/custom-fields.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Modifica in massa in tre passi, sul servizio di `/bulk-changes`: cosa cambiare, il riepilogo
	 * (prima e dopo, saltati e perché) e l'esito, da cui si annulla o si riselezionano i saltati.
	 */
	let {
		open = $bindable(false),
		entity,
		ids,
		targets,
		lists,
		onreselect
	}: {
		open: boolean;
		entity: 'memberships' | 'persons';
		ids: string[];
		targets: BulkTarget[];
		lists: CustomList[];
		/** Seleziona di nuovo i record saltati, per riprovare. */
		onreselect: (ids: string[]) => void;
	} = $props();

	type Change = Schemas['BulkChange'];
	let pick = $state('0');
	let form = $state<Record<string, unknown>>({});
	let clear = $state(false);
	let category = $state('');
	let change = $state<Change | null>(null);
	let reviewOpen = $state(false);
	let doneOpen = $state(false);
	const target = $derived(targets[Number(pick)]);

	$effect(() => {
		if (!open) return;
		pick = '0';
		form = {};
		clear = false;
		category = '';
	});

	function values(): Record<string, unknown> {
		if (target.kind === 'category') return { category };
		const key = target.field.key;
		const value = form[key];
		// un valore vuoto non cancella: per togliere il valore serve «Svuota il campo»
		if (!clear && (value == null || value === '' || (Array.isArray(value) && !value.length)))
			throw new UserError(m.bulk_edit_value_required());
		return { [key]: clear ? null : value };
	}

	async function preview() {
		change = await api<Change>('/bulk-changes', {
			method: 'POST',
			body: {
				entity,
				action: target.kind === 'category' ? 'set_category' : 'set_custom',
				ids,
				values: values() as Schemas['BulkInput']['values']
			} satisfies Schemas['BulkInput']
		});
		reviewOpen = true;
	}
	async function run() {
		change = await api<Change>(`/bulk-changes/${change!.id}/run`, { method: 'POST' });
		doneOpen = true;
	}
	async function undo() {
		change = await api<Change>(`/bulk-changes/${change!.id}/reversal`, { method: 'POST' });
	}

	/** Il valore di un record, prima o dopo, come si legge. */
	function shown(v: unknown): string {
		if (target.kind === 'category')
			return target.choices.find((c) => c.value === v)?.label ?? String(v ?? '—');
		const value = (v as Record<string, unknown> | null)?.[target.field.key];
		return customValue(target.field, value, lists);
	}
	const reasons: Record<string, () => string> = {
		'bulk.unchanged': m.bulk_reason_unchanged,
		'bulk.changed': m.bulk_reason_changed,
		'membership.ended': m.bulk_reason_ended,
		not_found: m.bulk_reason_not_found
	};
	const reason = (code: string | null | undefined) => (code && reasons[code]?.()) ?? code ?? '';
	const items = (outcome: string) => change?.items.filter((i) => i.outcome === outcome) ?? [];
	const LIMIT = 50;
</script>

<FormDialog
	bind:open
	title={entity === 'memberships'
		? m.bulk_edit_title_members({ count: ids.length })
		: m.bulk_edit_title_people({ count: ids.length })}
	submitLabel={m.bulk_edit_preview()}
	doneMessage={m.bulk_edit_preview_ready()}
	onsubmit={preview}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="bulk-what">{m.bulk_edit_what()}</Field.FieldLabel>
			<Choice
				id="bulk-what"
				items={targets.map((t, i) => ({ value: String(i), label: t.label }))}
				bind:value={pick}
				onchange={() => ((form = {}), (clear = false), (category = ''))}
			/>
		</Field.Field>
		{#if target?.kind === 'category'}
			<Field.Field>
				<Field.FieldLabel for="bulk-category">{m.bulk_edit_new_value()}</Field.FieldLabel>
				<Choice id="bulk-category" required items={target.choices} bind:value={category} />
			</Field.Field>
		{:else if target?.kind === 'custom'}
			{#if !clear}
				<CustomFieldInputs fields={[target.field]} {lists} bind:form prefix="bulk" />
			{/if}
			<Field.Field orientation="horizontal">
				<Checkbox id="bulk-clear" bind:checked={clear} />
				<Field.FieldLabel for="bulk-clear" class="font-normal"
					>{m.bulk_edit_clear()}</Field.FieldLabel
				>
			</Field.Field>
			<Field.FieldDescription>{m.bulk_edit_clear_hint()}</Field.FieldDescription>
		{/if}
	</Field.FieldGroup>
</FormDialog>

{#if change}
	<FormDialog
		bind:open={reviewOpen}
		wide
		title={m.bulk_edit_review({ changed: change.changed, skipped: change.skipped })}
		submitLabel={m.bulk_edit_apply({ count: change.changed })}
		doneMessage={m.bulk_edit_applied()}
		disabled={change.changed === 0}
		onsubmit={run}
	>
		{@render outcome('pending', true)}
		{@render outcome('skipped', false)}
	</FormDialog>

	<FormDialog
		bind:open={doneOpen}
		title={change.status === 'undone'
			? m.bulk_edit_undone_title()
			: m.bulk_edit_done({ changed: change.changed, skipped: change.skipped })}
		submitLabel={m.bulk_edit_undo()}
		cancelLabel={m.close()}
		doneMessage={m.bulk_edit_undone()}
		destructive
		disabled={change.status !== 'applied'}
		onsubmit={undo}
	>
		{@render outcome('applied', true)}
		{@render outcome('skipped', false)}
		{#if items('skipped').length > 0}
			<button
				type="button"
				class="self-start text-sm font-medium underline underline-offset-4"
				onclick={() => (onreselect(items('skipped').map((i) => i.id)), (doneOpen = false))}
			>
				{m.bulk_edit_reselect({ count: items('skipped').length })}
			</button>
		{/if}
	</FormDialog>
{/if}

{#snippet outcome(kind: string, values: boolean)}
	{@const list = items(kind)}
	{#if list.length > 0}
		<section class="flex flex-col gap-2">
			<h3 class="text-sm font-medium">
				{values ? m.bulk_edit_changes() : m.bulk_edit_skipped()}
			</h3>
			<ul class="flex flex-col gap-1 text-sm">
				{#each list.slice(0, LIMIT) as i (i.id)}
					<li class="flex flex-wrap gap-x-2">
						<span class="font-medium">{i.label || '—'}</span>
						{#if values}
							<span class="text-muted-foreground">{shown(i.before)} → {shown(i.after)}</span>
						{:else}
							<span class="text-muted-foreground">{reason(i.reason)}</span>
						{/if}
					</li>
				{/each}
			</ul>
			{#if list.length > LIMIT}
				<p class="text-xs text-muted-foreground">
					{m.bulk_edit_more({ count: list.length - LIMIT })}
				</p>
			{/if}
		</section>
	{/if}
{/snippet}
